//! Streaming, read-only parser for Android Sparse images.
//!
//! Payload bytes are processed incrementally through fixed-size buffers for CRC validation. No image is expanded,
//! extracted, or written to disk. CRC validation checks integrity, not image authenticity.

use std::io::{self, Read};

const SPARSE_MAGIC: u32 = 0xed26_ff3a;
const FILE_HEADER_MIN: u16 = 28;
const CHUNK_HEADER_MIN: u16 = 12;
const MAX_HEADER_BYTES: u16 = 4096;
const MAX_CHUNKS: u32 = 1_000_000;
const DISCARD_BUFFER_BYTES: usize = 64 * 1024;

const CHUNK_RAW: u16 = 0xcac1;
const CHUNK_FILL: u16 = 0xcac2;
const CHUNK_DONT_CARE: u16 = 0xcac3;
const CHUNK_CRC32: u16 = 0xcac4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SparseImageReport {
    pub major_version: u16,
    pub minor_version: u16,
    pub block_size: u32,
    pub total_blocks: u32,
    pub total_chunks: u32,
    pub logical_size: u64,
    pub raw_chunks: u32,
    pub raw_blocks: u64,
    pub raw_payload_bytes: u64,
    pub fill_chunks: u32,
    pub fill_blocks: u64,
    pub dont_care_chunks: u32,
    pub dont_care_blocks: u64,
    pub crc32_chunks: u32,
    pub image_checksum: u32,
    pub crc32_chunks_validated: u32,
    pub image_checksum_status: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SparseParseError {
    Io,
    NotSparse,
    UnsupportedVersion,
    InvalidHeader,
    InvalidBlockSize,
    TooManyChunks,
    InvalidChunk,
    SizeOverflow,
    BlockCountMismatch,
    TrailingData,
    InvalidChecksum,
}

fn read_exact<R: Read>(reader: &mut R, bytes: &mut [u8]) -> Result<(), SparseParseError> {
    reader.read_exact(bytes).map_err(|_| SparseParseError::Io)
}

fn read_u16(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

const fn make_crc32_table() -> [u32; 256] {
    let mut table = [0_u32; 256];
    let mut index = 0;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 {
                (value >> 1) ^ 0xedb8_8320
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

const CRC32_TABLE: [u32; 256] = make_crc32_table();

fn crc32_update(mut state: u32, bytes: &[u8]) -> u32 {
    for byte in bytes {
        let index = ((state ^ u32::from(*byte)) & 0xff) as usize;
        state = CRC32_TABLE[index] ^ (state >> 8);
    }
    state
}

fn crc32_final(state: u32) -> u32 {
    !state
}

fn consume_crc<R: Read>(
    reader: &mut R,
    mut remaining: u64,
    state: &mut u32,
) -> Result<(), SparseParseError> {
    let mut buffer = [0_u8; DISCARD_BUFFER_BYTES];
    while remaining > 0 {
        let count = usize::try_from(remaining.min(buffer.len() as u64))
            .map_err(|_| SparseParseError::SizeOverflow)?;
        read_exact(reader, &mut buffer[..count])?;
        *state = crc32_update(*state, &buffer[..count]);
        remaining -= count as u64;
    }
    Ok(())
}

fn consume_fill(mut remaining: u64, pattern: [u8; 4], state: &mut u32) {
    let mut buffer = [0_u8; DISCARD_BUFFER_BYTES];
    for (index, byte) in buffer.iter_mut().enumerate() {
        *byte = pattern[index % 4];
    }
    while remaining > 0 {
        let count = remaining.min(buffer.len() as u64) as usize;
        *state = crc32_update(*state, &buffer[..count]);
        remaining -= count as u64;
    }
}

fn crc32_zero_byte(state: u32) -> u32 {
    CRC32_TABLE[(state & 0xff) as usize] ^ (state >> 8)
}

fn gf2_matrix_times(matrix: &[u32; 32], mut vector: u32) -> u32 {
    let mut sum = 0_u32;
    let mut index = 0;
    while vector != 0 {
        if vector & 1 != 0 {
            sum ^= matrix[index];
        }
        vector >>= 1;
        index += 1;
    }
    sum
}

fn gf2_matrix_square(matrix: &[u32; 32]) -> [u32; 32] {
    let mut square = [0_u32; 32];
    for (index, value) in square.iter_mut().enumerate() {
        *value = gf2_matrix_times(matrix, matrix[index]);
    }
    square
}

/// Advance the unfinalized CRC state as if `byte_count` zero bytes were appended.
/// This is logarithmic in the zero-run length and avoids scanning multi-GiB
/// DONT_CARE ranges byte by byte.
fn crc32_advance_zero_bytes(mut state: u32, mut byte_count: u64) -> u32 {
    let mut operator = [0_u32; 32];
    for (bit, value) in operator.iter_mut().enumerate() {
        *value = crc32_zero_byte(1_u32 << bit);
    }

    while byte_count != 0 {
        if byte_count & 1 != 0 {
            state = gf2_matrix_times(&operator, state);
        }
        byte_count >>= 1;
        if byte_count != 0 {
            operator = gf2_matrix_square(&operator);
        }
    }
    state
}

fn consume_zeros(remaining: u64, state: &mut u32) {
    *state = crc32_advance_zero_bytes(*state, remaining);
}

fn discard_exact<R: Read>(reader: &mut R, mut remaining: u64) -> Result<(), SparseParseError> {
    let mut buffer = [0_u8; DISCARD_BUFFER_BYTES];
    while remaining > 0 {
        let count = usize::try_from(remaining.min(buffer.len() as u64))
            .map_err(|_| SparseParseError::SizeOverflow)?;
        read_exact(reader, &mut buffer[..count])?;
        remaining -= count as u64;
    }
    Ok(())
}

/// Parse an Android Sparse v1.x stream without expanding or retaining its payload.
///
/// Reading through EOF also allows a ZIP entry reader to validate its CRC.
pub fn inspect_sparse<R: Read>(reader: &mut R) -> Result<SparseImageReport, SparseParseError> {
    let mut magic = [0_u8; 4];
    read_exact(reader, &mut magic)?;
    if u32::from_le_bytes(magic) != SPARSE_MAGIC {
        return Err(SparseParseError::NotSparse);
    }

    let mut header = [0_u8; FILE_HEADER_MIN as usize];
    header[..4].copy_from_slice(&magic);
    read_exact(reader, &mut header[4..])?;

    let major_version = read_u16(&header, 4);
    let minor_version = read_u16(&header, 6);
    let file_header_size = read_u16(&header, 8);
    let chunk_header_size = read_u16(&header, 10);
    let block_size = read_u32(&header, 12);
    let total_blocks = read_u32(&header, 16);
    let total_chunks = read_u32(&header, 20);
    let header_checksum = read_u32(&header, 24);

    if major_version != 1 {
        return Err(SparseParseError::UnsupportedVersion);
    }
    if file_header_size < FILE_HEADER_MIN
        || chunk_header_size < CHUNK_HEADER_MIN
        || file_header_size > MAX_HEADER_BYTES
        || chunk_header_size > MAX_HEADER_BYTES
        || total_blocks == 0
    {
        return Err(SparseParseError::InvalidHeader);
    }
    if block_size == 0 || block_size % 4 != 0 {
        return Err(SparseParseError::InvalidBlockSize);
    }
    if total_chunks == 0 || total_chunks > MAX_CHUNKS {
        return Err(SparseParseError::TooManyChunks);
    }

    discard_exact(reader, u64::from(file_header_size - FILE_HEADER_MIN))?;

    let mut report = SparseImageReport {
        major_version,
        minor_version,
        block_size,
        total_blocks,
        total_chunks,
        logical_size: u64::from(block_size)
            .checked_mul(u64::from(total_blocks))
            .ok_or(SparseParseError::SizeOverflow)?,
        raw_chunks: 0,
        raw_blocks: 0,
        raw_payload_bytes: 0,
        fill_chunks: 0,
        fill_blocks: 0,
        dont_care_chunks: 0,
        dont_care_blocks: 0,
        crc32_chunks: 0,
        image_checksum: header_checksum,
        crc32_chunks_validated: 0,
        image_checksum_status: if header_checksum == 0 {
            "not_provided"
        } else {
            "pending"
        },
    };

    let mut covered_blocks = 0_u64;
    let mut crc_state = !0_u32;
    for _ in 0..total_chunks {
        let mut chunk_header = [0_u8; CHUNK_HEADER_MIN as usize];
        read_exact(reader, &mut chunk_header)?;
        let chunk_type = read_u16(&chunk_header, 0);
        let chunk_blocks = read_u32(&chunk_header, 4);
        let total_size = read_u32(&chunk_header, 8);

        if total_size < u32::from(chunk_header_size) {
            return Err(SparseParseError::InvalidChunk);
        }
        let payload_size = u64::from(total_size - u32::from(chunk_header_size));
        let expected_payload = match chunk_type {
            CHUNK_RAW => u64::from(chunk_blocks)
                .checked_mul(u64::from(block_size))
                .ok_or(SparseParseError::SizeOverflow)?,
            CHUNK_FILL | CHUNK_CRC32 => 4,
            CHUNK_DONT_CARE => 0,
            _ => return Err(SparseParseError::InvalidChunk),
        };
        if payload_size != expected_payload || (chunk_type == CHUNK_CRC32 && chunk_blocks != 0) {
            return Err(SparseParseError::InvalidChunk);
        }

        discard_exact(reader, u64::from(chunk_header_size - CHUNK_HEADER_MIN))?;

        match chunk_type {
            CHUNK_RAW => {
                consume_crc(reader, payload_size, &mut crc_state)?;
                report.raw_chunks += 1;
                report.raw_blocks += u64::from(chunk_blocks);
                report.raw_payload_bytes = report
                    .raw_payload_bytes
                    .checked_add(payload_size)
                    .ok_or(SparseParseError::SizeOverflow)?;
                covered_blocks += u64::from(chunk_blocks);
            }
            CHUNK_FILL => {
                let mut pattern = [0_u8; 4];
                read_exact(reader, &mut pattern)?;
                consume_fill(
                    u64::from(chunk_blocks) * u64::from(block_size),
                    pattern,
                    &mut crc_state,
                );
                report.fill_chunks += 1;
                report.fill_blocks += u64::from(chunk_blocks);
                covered_blocks += u64::from(chunk_blocks);
            }
            CHUNK_DONT_CARE => {
                consume_zeros(
                    u64::from(chunk_blocks) * u64::from(block_size),
                    &mut crc_state,
                );
                report.dont_care_chunks += 1;
                report.dont_care_blocks += u64::from(chunk_blocks);
                covered_blocks += u64::from(chunk_blocks);
            }
            CHUNK_CRC32 => {
                let mut expected = [0_u8; 4];
                read_exact(reader, &mut expected)?;
                if read_u32(&expected, 0) != crc32_final(crc_state) {
                    return Err(SparseParseError::InvalidChecksum);
                }
                report.crc32_chunks += 1;
                report.crc32_chunks_validated += 1;
            }
            _ => return Err(SparseParseError::InvalidChunk),
        }
        if covered_blocks > u64::from(total_blocks) {
            return Err(SparseParseError::BlockCountMismatch);
        }
    }

    if covered_blocks != u64::from(total_blocks) {
        return Err(SparseParseError::BlockCountMismatch);
    }

    if report.image_checksum != 0 {
        if crc32_final(crc_state) != report.image_checksum {
            return Err(SparseParseError::InvalidChecksum);
        }
        report.image_checksum_status = "valid";
    }

    let mut trailing = [0_u8; 1];
    match reader.read(&mut trailing) {
        Ok(0) => {}
        Ok(_) => return Err(SparseParseError::TrailingData),
        Err(error) if error.kind() == io::ErrorKind::Interrupted => {
            return Err(SparseParseError::Io)
        }
        Err(_) => return Err(SparseParseError::Io),
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::{inspect_sparse, SparseParseError};
    use std::io::Cursor;

    fn sparse(chunks: &[(u16, u32, Vec<u8>)], total_blocks: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0xed26_ff3au32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes.extend_from_slice(&28_u16.to_le_bytes());
        bytes.extend_from_slice(&12_u16.to_le_bytes());
        bytes.extend_from_slice(&4096_u32.to_le_bytes());
        bytes.extend_from_slice(&total_blocks.to_le_bytes());
        bytes.extend_from_slice(&(chunks.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&0_u32.to_le_bytes());

        for (kind, blocks, payload) in chunks {
            bytes.extend_from_slice(&kind.to_le_bytes());
            bytes.extend_from_slice(&0_u16.to_le_bytes());
            bytes.extend_from_slice(&blocks.to_le_bytes());
            bytes.extend_from_slice(&(12_u32 + payload.len() as u32).to_le_bytes());
            bytes.extend_from_slice(payload);
        }
        bytes
    }

    #[test]
    fn zero_run_matrix_matches_incremental_crc_for_small_lengths() {
        for length in [0_usize, 1, 2, 3, 4, 31, 256, 4096, 65_537] {
            let zeros = vec![0_u8; length];
            let expected = super::crc32_update(!0_u32, &zeros);
            let actual = super::crc32_advance_zero_bytes(!0_u32, length as u64);
            assert_eq!(actual, expected, "zero run length {length}");
        }
    }

    #[test]
    fn zero_run_matrix_composes_for_multi_gib_ranges() {
        let initial = 0x1234_5678_u32;
        let first = 3_u64 * 1024 * 1024 * 1024;
        let second = 5_u64 * 1024 * 1024 * 1024;
        let combined = super::crc32_advance_zero_bytes(initial, first + second);
        let sequential = super::crc32_advance_zero_bytes(
            super::crc32_advance_zero_bytes(initial, first),
            second,
        );
        assert_eq!(combined, sequential);
    }

    #[test]
    fn accepts_higher_minor_version_with_compatible_headers() {
        let mut image = sparse(&[(0xcac3, 1, Vec::new())], 1);
        image[6..8].copy_from_slice(&1_u16.to_le_bytes());
        let report = inspect_sparse(&mut Cursor::new(image)).expect("compatible v1 minor version");
        assert_eq!(report.major_version, 1);
        assert_eq!(report.minor_version, 1);
    }

    #[test]
    fn rejects_unsupported_major_version() {
        let mut image = sparse(&[(0xcac3, 1, Vec::new())], 1);
        image[4..6].copy_from_slice(&2_u16.to_le_bytes());
        assert_eq!(
            inspect_sparse(&mut Cursor::new(image)),
            Err(SparseParseError::UnsupportedVersion)
        );
    }

    #[test]
    fn crc32_matches_ieee_check_vector() {
        assert_eq!(
            super::crc32_final(super::crc32_update(!0_u32, b"123456789")),
            0xcbf4_3926
        );
    }

    #[test]
    fn parses_raw_and_dont_care_chunks_without_expanding() {
        let image = sparse(&[(0xcac1, 1, vec![0x5a; 4096]), (0xcac3, 2, Vec::new())], 3);
        let report = inspect_sparse(&mut Cursor::new(image)).expect("valid sparse image");
        assert_eq!(report.logical_size, 12_288);
        assert_eq!(report.raw_blocks, 1);
        assert_eq!(report.raw_payload_bytes, 4096);
        assert_eq!(report.dont_care_blocks, 2);
    }

    #[test]
    fn parses_fill_and_crc_chunks() {
        let mut crc_state = !0_u32;
        super::consume_fill(4096, [1, 2, 3, 4], &mut crc_state);
        let checksum = super::crc32_final(crc_state);
        let image = sparse(
            &[
                (0xcac2, 1, vec![1, 2, 3, 4]),
                (0xcac4, 0, checksum.to_le_bytes().to_vec()),
            ],
            1,
        );
        let report = inspect_sparse(&mut Cursor::new(image)).expect("valid fill image");
        assert_eq!(report.fill_blocks, 1);
        assert_eq!(report.crc32_chunks, 1);
    }

    #[test]
    fn validates_raw_chunk_crc_and_rejects_corruption() {
        let payload = vec![0x5a; 4096];
        let mut state = !0_u32;
        state = super::crc32_update(state, &payload);
        let checksum = super::crc32_final(state);
        let valid = sparse(
            &[
                (0xcac1, 1, payload.clone()),
                (0xcac4, 0, checksum.to_le_bytes().to_vec()),
            ],
            1,
        );
        let report = inspect_sparse(&mut Cursor::new(valid)).expect("valid RAW CRC");
        assert_eq!(report.crc32_chunks_validated, 1);

        let invalid = sparse(
            &[
                (0xcac1, 1, payload),
                (0xcac4, 0, (checksum ^ 1).to_le_bytes().to_vec()),
            ],
            1,
        );
        assert_eq!(
            inspect_sparse(&mut Cursor::new(invalid)),
            Err(SparseParseError::InvalidChecksum)
        );
    }

    #[test]
    fn validates_dont_care_crc_as_logical_zero_bytes() {
        let mut state = !0_u32;
        super::consume_zeros(4096, &mut state);
        let checksum = super::crc32_final(state);
        let image = sparse(
            &[
                (0xcac3, 1, Vec::new()),
                (0xcac4, 0, checksum.to_le_bytes().to_vec()),
            ],
            1,
        );
        let report = inspect_sparse(&mut Cursor::new(image)).expect("valid DONT_CARE CRC");
        assert_eq!(report.dont_care_blocks, 1);
        assert_eq!(report.crc32_chunks_validated, 1);
    }

    #[test]
    fn parses_three_gib_dont_care_with_crc_without_expansion() {
        const THREE_GIB_BLOCKS: u32 = 786_432;
        let mut state = !0_u32;
        super::consume_zeros(3_u64 * 1024 * 1024 * 1024, &mut state);
        let checksum = super::crc32_final(state);
        let image = sparse(
            &[
                (0xcac3, THREE_GIB_BLOCKS, Vec::new()),
                (0xcac4, 0, checksum.to_le_bytes().to_vec()),
            ],
            THREE_GIB_BLOCKS,
        );
        let report = inspect_sparse(&mut Cursor::new(image)).expect("valid 3 GiB DONT_CARE image");
        assert_eq!(report.logical_size, 3_u64 * 1024 * 1024 * 1024);
        assert_eq!(report.dont_care_blocks, u64::from(THREE_GIB_BLOCKS));
        assert_eq!(report.crc32_chunks_validated, 1);
    }

    #[test]
    fn validates_nonzero_global_image_checksum() {
        let payload = vec![0x33; 4096];
        let mut state = !0_u32;
        state = super::crc32_update(state, &payload);
        let checksum = super::crc32_final(state);
        let mut image = sparse(&[(0xcac1, 1, payload)], 1);
        image[24..28].copy_from_slice(&checksum.to_le_bytes());
        let report = inspect_sparse(&mut Cursor::new(image)).expect("valid global checksum");
        assert_eq!(report.image_checksum_status, "valid");
    }

    #[test]
    fn rejects_corrupted_global_image_checksum() {
        let payload = vec![0x33; 4096];
        let mut state = !0_u32;
        state = super::crc32_update(state, &payload);
        let checksum = super::crc32_final(state);
        let mut image = sparse(&[(0xcac1, 1, payload)], 1);
        image[24..28].copy_from_slice(&(checksum ^ 1).to_le_bytes());
        assert_eq!(
            inspect_sparse(&mut Cursor::new(image)),
            Err(SparseParseError::InvalidChecksum)
        );
    }

    #[test]
    fn rejects_invalid_magic_and_incomplete_payload() {
        assert_eq!(
            inspect_sparse(&mut Cursor::new(b"not sparse")),
            Err(SparseParseError::NotSparse)
        );
        let image = sparse(&[(0xcac1, 1, vec![0; 10])], 1);
        assert_eq!(
            inspect_sparse(&mut Cursor::new(image)),
            Err(SparseParseError::InvalidChunk)
        );
    }

    #[test]
    fn rejects_block_coverage_mismatch_and_trailing_bytes() {
        let mismatch = sparse(&[(0xcac1, 1, vec![0; 4096])], 2);
        assert_eq!(
            inspect_sparse(&mut Cursor::new(mismatch)),
            Err(SparseParseError::BlockCountMismatch)
        );

        let mut trailing = sparse(&[(0xcac3, 1, Vec::new())], 1);
        trailing.push(0);
        assert_eq!(
            inspect_sparse(&mut Cursor::new(trailing)),
            Err(SparseParseError::TrailingData)
        );
    }
}
