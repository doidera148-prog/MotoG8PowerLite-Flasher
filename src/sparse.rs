//! Streaming, read-only parser for Android Sparse images.
//!
//! Payload bytes are discarded through a fixed-size buffer. No image is expanded,
//! extracted, or written to disk. This validates structure, not image authenticity.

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
    pub header_checksum: u32,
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

/// Parse an Android Sparse v1.0 stream without expanding or retaining its payload.
///
/// Reading through EOF also allows a ZIP entry reader to validate its CRC.
pub fn inspect_sparse<R: Read>(reader: &mut R) -> Result<SparseImageReport, SparseParseError> {
    let mut header = [0_u8; FILE_HEADER_MIN as usize];
    read_exact(reader, &mut header)?;

    if read_u32(&header, 0) != SPARSE_MAGIC {
        return Err(SparseParseError::NotSparse);
    }

    let major_version = read_u16(&header, 4);
    let minor_version = read_u16(&header, 6);
    let file_header_size = read_u16(&header, 8);
    let chunk_header_size = read_u16(&header, 10);
    let block_size = read_u32(&header, 12);
    let total_blocks = read_u32(&header, 16);
    let total_chunks = read_u32(&header, 20);
    let header_checksum = read_u32(&header, 24);

    if major_version != 1 || minor_version > 0 {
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
        header_checksum,
    };

    let mut covered_blocks = 0_u64;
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
        if payload_size != expected_payload
            || (chunk_type == CHUNK_CRC32 && chunk_blocks != 0)
        {
            return Err(SparseParseError::InvalidChunk);
        }

        discard_exact(reader, u64::from(chunk_header_size - CHUNK_HEADER_MIN))?;
        discard_exact(reader, payload_size)?;

        match chunk_type {
            CHUNK_RAW => {
                report.raw_chunks += 1;
                report.raw_blocks += u64::from(chunk_blocks);
                report.raw_payload_bytes = report
                    .raw_payload_bytes
                    .checked_add(payload_size)
                    .ok_or(SparseParseError::SizeOverflow)?;
                covered_blocks += u64::from(chunk_blocks);
            }
            CHUNK_FILL => {
                report.fill_chunks += 1;
                report.fill_blocks += u64::from(chunk_blocks);
                covered_blocks += u64::from(chunk_blocks);
            }
            CHUNK_DONT_CARE => {
                report.dont_care_chunks += 1;
                report.dont_care_blocks += u64::from(chunk_blocks);
                covered_blocks += u64::from(chunk_blocks);
            }
            CHUNK_CRC32 => report.crc32_chunks += 1,
            _ => return Err(SparseParseError::InvalidChunk),
        }
        if covered_blocks > u64::from(total_blocks) {
            return Err(SparseParseError::BlockCountMismatch);
        }
    }

    if covered_blocks != u64::from(total_blocks) {
        return Err(SparseParseError::BlockCountMismatch);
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
    fn parses_raw_and_dont_care_chunks_without_expanding() {
        let image = sparse(
            &[
                (0xcac1, 1, vec![0x5a; 4096]),
                (0xcac3, 2, Vec::new()),
            ],
            3,
        );
        let report = inspect_sparse(&mut Cursor::new(image)).expect("valid sparse image");
        assert_eq!(report.logical_size, 12_288);
        assert_eq!(report.raw_blocks, 1);
        assert_eq!(report.raw_payload_bytes, 4096);
        assert_eq!(report.dont_care_blocks, 2);
    }

    #[test]
    fn parses_fill_and_crc_chunks() {
        let image = sparse(
            &[
                (0xcac2, 1, vec![1, 2, 3, 4]),
                (0xcac4, 0, vec![0, 0, 0, 0]),
            ],
            1,
        );
        let report = inspect_sparse(&mut Cursor::new(image)).expect("valid fill image");
        assert_eq!(report.fill_blocks, 1);
        assert_eq!(report.crc32_chunks, 1);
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
