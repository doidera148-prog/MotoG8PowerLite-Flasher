//! Read-only firmware package inspection.
//!
//! ZIP entries are inventoried from the central directory. No entry is extracted,
//! executed, or written to disk. The raw archive is streamed through SHA-256.

use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use zip::ZipArchive;

const MAX_ARCHIVE_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_ENTRY_COUNT: usize = 20_000;
const MAX_ENTRY_UNCOMPRESSED_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const HASH_BUFFER_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwareEntry {
    /// Archive-internal name only. This value is never used as a filesystem path.
    pub name: String,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub crc32: u32,
    pub is_directory: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwareInspection {
    pub archive_size: u64,
    pub sha256: String,
    pub entries: Vec<FirmwareEntry>,
    pub total_uncompressed_size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirmwareInspectionError {
    Io(String),
    ArchiveTooLarge,
    TooManyEntries,
    EntryTooLarge,
    TotalUncompressedSizeTooLarge,
    InvalidZip,
    HashReadFailed,
}

fn sha256_reader<R: Read>(mut reader: R, max_bytes: u64) -> Result<(String, u64), FirmwareInspectionError> {
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; HASH_BUFFER_BYTES];
    let mut total = 0_u64;

    loop {
        let count = reader
            .read(&mut buffer)
            .map_err(|_| FirmwareInspectionError::HashReadFailed)?;
        if count == 0 {
            break;
        }

        total = total
            .checked_add(count as u64)
            .ok_or(FirmwareInspectionError::ArchiveTooLarge)?;
        if total > max_bytes {
            return Err(FirmwareInspectionError::ArchiveTooLarge);
        }
        hasher.update(&buffer[..count]);
    }

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        write!(&mut hex, "{byte:02x}").expect("writing to String cannot fail");
    }

    Ok((hex, total))
}

/// Inspect a ZIP firmware package without extracting or executing any content.
///
/// The archive size, entry count, individual expanded entry size, and total expanded
/// size are bounded. The returned entry names are descriptive metadata only.
pub fn inspect_zip_package(path: &Path) -> Result<FirmwareInspection, FirmwareInspectionError> {
    let metadata = std::fs::metadata(path)
        .map_err(|error| FirmwareInspectionError::Io(error.to_string()))?;
    if !metadata.is_file() {
        return Err(FirmwareInspectionError::InvalidZip);
    }

    let archive_size = metadata.len();
    if archive_size > MAX_ARCHIVE_BYTES {
        return Err(FirmwareInspectionError::ArchiveTooLarge);
    }

    let hash_file = File::open(path)
        .map_err(|error| FirmwareInspectionError::Io(error.to_string()))?;
    let (sha256, hashed_size) = sha256_reader(hash_file, MAX_ARCHIVE_BYTES)?;
    if hashed_size != archive_size {
        return Err(FirmwareInspectionError::Io("file size changed during inspection".to_owned()));
    }

    let archive_file = File::open(path)
        .map_err(|error| FirmwareInspectionError::Io(error.to_string()))?;
    let mut archive =
        ZipArchive::new(archive_file).map_err(|_| FirmwareInspectionError::InvalidZip)?;

    if archive.len() > MAX_ENTRY_COUNT {
        return Err(FirmwareInspectionError::TooManyEntries);
    }

    let mut entries = Vec::with_capacity(archive.len());
    let mut total_uncompressed_size = 0_u64;

    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|_| FirmwareInspectionError::InvalidZip)?;
        let uncompressed_size = entry.size();
        if uncompressed_size > MAX_ENTRY_UNCOMPRESSED_BYTES {
            return Err(FirmwareInspectionError::EntryTooLarge);
        }

        total_uncompressed_size = total_uncompressed_size
            .checked_add(uncompressed_size)
            .ok_or(FirmwareInspectionError::TotalUncompressedSizeTooLarge)?;
        if total_uncompressed_size > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err(FirmwareInspectionError::TotalUncompressedSizeTooLarge);
        }

        entries.push(FirmwareEntry {
            name: entry.name().to_owned(),
            compressed_size: entry.compressed_size(),
            uncompressed_size,
            crc32: entry.crc32(),
            is_directory: entry.is_dir(),
        });
    }

    Ok(FirmwareInspection {
        archive_size,
        sha256,
        entries,
        total_uncompressed_size,
    })
}

#[cfg(test)]
mod tests {
    use super::{sha256_reader, FirmwareInspectionError, MAX_ARCHIVE_BYTES};
    use std::io::Cursor;

    #[test]
    fn hashes_bytes_with_sha256() {
        let (digest, size) = sha256_reader(Cursor::new(b"abc"), 3).expect("hash input");
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(size, 3);
    }

    #[test]
    fn rejects_input_over_configured_hash_limit() {
        let result = sha256_reader(Cursor::new(b"four"), 3);
        assert_eq!(result, Err(FirmwareInspectionError::ArchiveTooLarge));
    }

    #[test]
    fn archive_limit_is_finite_and_supports_large_factory_packages() {
        assert_eq!(MAX_ARCHIVE_BYTES, 8 * 1024 * 1024 * 1024);
    }
}
