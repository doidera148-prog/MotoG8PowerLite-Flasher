//! Read-only firmware package inspection.
//!
//! ZIP entries are inventoried from the central directory. No entry is extracted,
//! executed, or written to disk. The raw archive is streamed through SHA-256.

use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use zip::ZipArchive;

const MAX_ARCHIVE_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_ENTRY_COUNT: usize = 20_000;
const MAX_ENTRY_UNCOMPRESSED_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MAX_TOTAL_UNCOMPRESSED_BYTES: u64 = 16 * 1024 * 1024 * 1024;
const MAX_COMPRESSION_RATIO: u64 = 10_000;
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
    CompressionRatioTooHigh,
    UnsafeEntryName,
    InvalidZip,
    HashReadFailed,
}

fn sha256_reader<R: Read>(
    mut reader: R,
    max_bytes: u64,
) -> Result<(String, u64), FirmwareInspectionError> {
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

fn validate_entry_name(name: &str) -> Result<(), FirmwareInspectionError> {
    if name.is_empty()
        || name.starts_with('/')
        || name.starts_with('\\')
        || name.contains('\\')
        || name.contains('\0')
        || name.split('/').any(|component| component == "..")
        || name
            .split('/')
            .next()
            .is_some_and(|component| component.contains(':'))
    {
        return Err(FirmwareInspectionError::UnsafeEntryName);
    }

    Ok(())
}

fn validate_entry_sizes(
    compressed_size: u64,
    uncompressed_size: u64,
) -> Result<(), FirmwareInspectionError> {
    if uncompressed_size > MAX_ENTRY_UNCOMPRESSED_BYTES {
        return Err(FirmwareInspectionError::EntryTooLarge);
    }

    if uncompressed_size > 0 {
        let Some(max_uncompressed_size) = compressed_size.checked_mul(MAX_COMPRESSION_RATIO) else {
            return Ok(());
        };
        if compressed_size == 0 || uncompressed_size > max_uncompressed_size {
            return Err(FirmwareInspectionError::CompressionRatioTooHigh);
        }
    }

    Ok(())
}

/// Inspect a ZIP firmware package without extracting or executing any content.
///
/// The archive size, entry count, individual expanded entry size, aggregate expanded
/// size, compression ratio, and archive-internal entry names are bounded/validated.
/// The same open file handle is hashed and then rewound for ZIP metadata inspection.
pub fn inspect_zip_package(path: &Path) -> Result<FirmwareInspection, FirmwareInspectionError> {
    let mut file = File::open(path)
        .map_err(|error| FirmwareInspectionError::Io(error.to_string()))?;
    let archive_size = file
        .metadata()
        .map_err(|error| FirmwareInspectionError::Io(error.to_string()))?
        .len();

    if !file
        .metadata()
        .map_err(|error| FirmwareInspectionError::Io(error.to_string()))?
        .is_file()
    {
        return Err(FirmwareInspectionError::InvalidZip);
    }

    if archive_size > MAX_ARCHIVE_BYTES {
        return Err(FirmwareInspectionError::ArchiveTooLarge);
    }

    let (sha256, hashed_size) = sha256_reader(&mut file, MAX_ARCHIVE_BYTES)?;
    if hashed_size != archive_size {
        return Err(FirmwareInspectionError::Io(
            "file size changed during inspection".to_owned(),
        ));
    }

    file.seek(SeekFrom::Start(0))
        .map_err(|error| FirmwareInspectionError::Io(error.to_string()))?;
    let mut archive = ZipArchive::new(file).map_err(|_| FirmwareInspectionError::InvalidZip)?;

    if archive.len() > MAX_ENTRY_COUNT {
        return Err(FirmwareInspectionError::TooManyEntries);
    }

    let mut entries = Vec::with_capacity(archive.len());
    let mut total_uncompressed_size = 0_u64;

    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|_| FirmwareInspectionError::InvalidZip)?;
        let name = entry.name().to_owned();
        validate_entry_name(&name)?;

        let compressed_size = entry.compressed_size();
        let uncompressed_size = entry.size();
        validate_entry_sizes(compressed_size, uncompressed_size)?;

        total_uncompressed_size = total_uncompressed_size
            .checked_add(uncompressed_size)
            .ok_or(FirmwareInspectionError::TotalUncompressedSizeTooLarge)?;
        if total_uncompressed_size > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err(FirmwareInspectionError::TotalUncompressedSizeTooLarge);
        }

        entries.push(FirmwareEntry {
            name,
            compressed_size,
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
    use super::{
        sha256_reader, validate_entry_name, validate_entry_sizes, FirmwareInspectionError,
        MAX_ARCHIVE_BYTES, MAX_COMPRESSION_RATIO,
    };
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

    #[test]
    fn accepts_normal_archive_entry_names() {
        assert!(validate_entry_name("flashfile.xml").is_ok());
        assert!(validate_entry_name("images/boot.img").is_ok());
    }

    #[test]
    fn rejects_unsafe_archive_entry_names() {
        for name in [
            "../outside.txt",
            "images/../../outside.txt",
            "/absolute/path",
            "\\absolute\\path",
            "C:/outside.txt",
            "images\\boot.img",
            "images/\0boot.img",
        ] {
            assert_eq!(
                validate_entry_name(name),
                Err(FirmwareInspectionError::UnsafeEntryName),
                "entry name should be rejected: {name:?}"
            );
        }
    }

    #[test]
    fn accepts_compression_ratio_at_or_below_limit() {
        assert!(validate_entry_sizes(1, MAX_COMPRESSION_RATIO).is_ok());
    }

    #[test]
    fn rejects_compression_ratio_above_limit() {
        assert_eq!(
            validate_entry_sizes(1, MAX_COMPRESSION_RATIO + 1),
            Err(FirmwareInspectionError::CompressionRatioTooHigh)
        );
    }

    #[test]
    fn rejects_nonempty_entry_with_zero_compressed_size() {
        assert_eq!(
            validate_entry_sizes(0, 1),
            Err(FirmwareInspectionError::CompressionRatioTooHigh)
        );
    }
}
