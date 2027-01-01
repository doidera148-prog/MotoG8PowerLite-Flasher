//! Read-only firmware package inspection.
//!
//! ZIP entries are inventoried from the central directory. No entry is extracted,
//! executed, or written to disk. The raw archive is streamed through SHA-256.

use crate::flashfile::{parse_flashfile_xml, FlashfileManifest, FlashfileParseError};
use crate::scatter::{parse_scatter, ScatterManifest, ScatterParseError};
use crate::sparse::{inspect_sparse, SparseImageReport, SparseParseError};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use zip::ZipArchive;

const MAX_FLASHFILE_XML_BYTES: u64 = 4 * 1024 * 1024;
const MAX_SCATTER_BYTES: u64 = 4 * 1024 * 1024;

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
    /// Distinct archive paths colliding under ASCII case-insensitive comparison.
    pub case_insensitive_collisions: Vec<Vec<String>>,
    /// Parsed metadata from a unique flashfile.xml entry, if the archive contains one.
    pub flashfile: Option<FlashfileArchiveReport>,
    /// Parsed MediaTek scatter inventory, when the archive contains one.
    pub scatter: Option<ScatterArchiveReport>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlashfileArchiveReport {
    pub manifest: FlashfileManifest,
    /// Exact archive entry names referenced by the XML and present as non-directory entries.
    pub present_files: Vec<String>,
    /// Exact archive entry names referenced by the XML but absent from the ZIP inventory.
    pub missing_files: Vec<String>,
}

/// One downloadable Scatter partition and its exact ZIP-entry resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScatterPartitionFile {
    pub partition_name: String,
    pub file_name: String,
    pub present: bool,
    /// Number of downloadable partitions that reference this exact filename.
    /// Values greater than one are informational; shared payloads are not rejected.
    pub referenced_by_partitions: usize,
}

/// Read-only inventory of the Scatter file and the downloadable image references it declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScatterArchiveReport {
    pub manifest: ScatterManifest,
    /// Referenced image names that exactly match non-directory ZIP entries.
    pub present_files: Vec<String>,
    /// Referenced image names with no exact non-directory ZIP entry.
    pub missing_files: Vec<String>,
    /// Per-partition resolution, retaining legitimate shared image references.
    pub partition_files: Vec<ScatterPartitionFile>,
}

/// Result of an explicit full-payload integrity pass. This validates ZIP stream CRC-32
/// and declared expanded sizes; it does not establish firmware authenticity or compatibility.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwarePayloadVerification {
    pub verified_entries: usize,
    pub verified_uncompressed_bytes: u64,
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
    DuplicateEntryName,
    InvalidZip,
    HashReadFailed,
    AmbiguousFlashfileManifest,
    FlashfileTooLarge,
    FlashfileReadFailed,
    FlashfileParse(FlashfileParseError),
    AmbiguousScatterManifest,
    ScatterTooLarge,
    ScatterReadFailed,
    ScatterParse(ScatterParseError),
    PayloadIntegrityFailed,
    PayloadEntryUnsupported,
    PayloadEntryTooLarge,
    PayloadTotalTooLarge,
    PayloadSizeMismatch,
    SparseEntryReadFailed,
    SparseParse(SparseParseError),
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

fn find_ascii_case_insensitive_collisions(entries: &[FirmwareEntry]) -> Vec<Vec<String>> {
    let mut groups: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for entry in entries {
        groups
            .entry(entry.name.to_ascii_lowercase())
            .or_default()
            .push(entry.name.clone());
    }
    let mut collisions: Vec<Vec<String>> = groups
        .into_values()
        .filter(|names| names.len() > 1)
        .map(|mut names| {
            names.sort();
            names
        })
        .collect();
    collisions.sort();
    collisions
}

fn resolve_archive_references(
    references: &[String],
    available_files: &HashSet<&str>,
) -> (Vec<String>, Vec<String>) {
    let mut present = Vec::new();
    let mut missing = Vec::new();

    for reference in references {
        if available_files.contains(reference.as_str()) {
            present.push(reference.clone());
        } else {
            missing.push(reference.clone());
        }
    }

    (present, missing)
}

fn validate_entry_name(name: &str) -> Result<(), FirmwareInspectionError> {
    if name.is_empty()
        || name.starts_with('/')
        || name.starts_with('\\')
        || name.contains('\\')
        || name.contains('\0')
        || {
            let path = name.strip_suffix('/').unwrap_or(name);
            path.is_empty()
                || path.split('/').any(|component| {
                    component.is_empty()
                        || component == "."
                        || component == ".."
                        || component.contains(':')
                })
        }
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
    let mut file =
        File::open(path).map_err(|error| FirmwareInspectionError::Io(error.to_string()))?;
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
    let mut entry_names = HashSet::with_capacity(archive.len());
    let mut total_uncompressed_size = 0_u64;
    let mut flashfile_index = None;
    let mut scatter_index = None;

    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|_| FirmwareInspectionError::InvalidZip)?;
        let name = entry.name().to_owned();
        validate_entry_name(&name)?;
        if !entry_names.insert(name.clone()) {
            return Err(FirmwareInspectionError::DuplicateEntryName);
        }

        let compressed_size = entry.compressed_size();
        let uncompressed_size = entry.size();
        validate_entry_sizes(compressed_size, uncompressed_size)?;

        total_uncompressed_size = total_uncompressed_size
            .checked_add(uncompressed_size)
            .ok_or(FirmwareInspectionError::TotalUncompressedSizeTooLarge)?;
        if total_uncompressed_size > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err(FirmwareInspectionError::TotalUncompressedSizeTooLarge);
        }

        let is_directory = entry.is_dir();
        if !is_directory {
            let basename = name.rsplit('/').next().unwrap_or_default();
            if basename.eq_ignore_ascii_case("flashfile.xml")
                && flashfile_index.replace(index).is_some()
            {
                return Err(FirmwareInspectionError::AmbiguousFlashfileManifest);
            }
            if basename
                .to_ascii_lowercase()
                .ends_with("_android_scatter.txt")
                && scatter_index.replace(index).is_some()
            {
                return Err(FirmwareInspectionError::AmbiguousScatterManifest);
            }
        }

        entries.push(FirmwareEntry {
            name,
            compressed_size,
            uncompressed_size,
            crc32: entry.crc32(),
            is_directory,
        });
    }

    let available_files: HashSet<&str> = entries
        .iter()
        .filter(|item| !item.is_directory)
        .map(|item| item.name.as_str())
        .collect();

    // Read only the manifest, through the already-open archive. Never extract it.
    let flashfile = if let Some(index) = flashfile_index {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| FirmwareInspectionError::InvalidZip)?;
        if entry.size() > MAX_FLASHFILE_XML_BYTES {
            return Err(FirmwareInspectionError::FlashfileTooLarge);
        }

        let mut xml = Vec::with_capacity(entry.size() as usize);
        entry
            .by_ref()
            .take(MAX_FLASHFILE_XML_BYTES + 1)
            .read_to_end(&mut xml)
            .map_err(|_| FirmwareInspectionError::FlashfileReadFailed)?;
        if xml.len() as u64 > MAX_FLASHFILE_XML_BYTES {
            return Err(FirmwareInspectionError::FlashfileTooLarge);
        }

        let manifest =
            parse_flashfile_xml(&xml).map_err(FirmwareInspectionError::FlashfileParse)?;
        let (present_files, missing_files) =
            resolve_archive_references(&manifest.referenced_files, &available_files);

        Some(FlashfileArchiveReport {
            manifest,
            present_files,
            missing_files,
        })
    } else {
        None
    };

    // Scatter is untrusted metadata only. Download flags never become device operations.
    let scatter = if let Some(index) = scatter_index {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| FirmwareInspectionError::InvalidZip)?;
        if entry.size() > MAX_SCATTER_BYTES {
            return Err(FirmwareInspectionError::ScatterTooLarge);
        }
        let mut text = Vec::with_capacity(entry.size() as usize);
        entry
            .by_ref()
            .take(MAX_SCATTER_BYTES + 1)
            .read_to_end(&mut text)
            .map_err(|_| FirmwareInspectionError::ScatterReadFailed)?;
        if text.len() as u64 > MAX_SCATTER_BYTES {
            return Err(FirmwareInspectionError::ScatterTooLarge);
        }
        let manifest = parse_scatter(&text).map_err(FirmwareInspectionError::ScatterParse)?;
        let downloadable_partitions: Vec<_> = manifest
            .partitions
            .iter()
            .filter(|partition| partition.download)
            .filter_map(|partition| {
                partition
                    .file_name
                    .as_ref()
                    .map(|file_name| (partition.name.clone(), file_name.clone()))
            })
            .collect();
        let downloadable_references: Vec<String> = downloadable_partitions
            .iter()
            .map(|(_, file_name)| file_name.clone())
            .collect();
        let (present_files, missing_files) =
            resolve_archive_references(&downloadable_references, &available_files);
        let mut reference_counts = std::collections::HashMap::new();
        for (_, file_name) in &downloadable_partitions {
            *reference_counts.entry(file_name.clone()).or_insert(0_usize) += 1;
        }
        let mut partition_files = Vec::with_capacity(downloadable_partitions.len());
        for (partition_name, file_name) in downloadable_partitions {
            let present = available_files.contains(file_name.as_str());
            partition_files.push(ScatterPartitionFile {
                partition_name,
                referenced_by_partitions: reference_counts[&file_name],
                file_name,
                present,
            });
        }
        Some(ScatterArchiveReport {
            manifest,
            present_files,
            missing_files,
            partition_files,
        })
    } else {
        None
    };

    let case_insensitive_collisions = find_ascii_case_insensitive_collisions(&entries);

    Ok(FirmwareInspection {
        archive_size,
        sha256,
        entries,
        total_uncompressed_size,
        case_insensitive_collisions,
        flashfile,
        scatter,
    })
}

/// Read-only Sparse inspection for the three large images in the investigated XT2055-2 package.
/// Each entry is streamed directly from the ZIP; no extraction or expansion occurs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SparseEntryInspection {
    pub name: String,
    pub present: bool,
    pub report: Option<SparseImageReport>,
}

/// Inspect the allowlisted system/userdata image names used by the XT2055-2 package.
/// Parsing consumes each selected ZIP entry to EOF, allowing the ZIP reader to validate CRC.
pub fn inspect_xt2055_sparse_entries(
    path: &Path,
) -> Result<Vec<SparseEntryInspection>, FirmwareInspectionError> {
    let file = File::open(path).map_err(|error| FirmwareInspectionError::Io(error.to_string()))?;
    let metadata = file
        .metadata()
        .map_err(|error| FirmwareInspectionError::Io(error.to_string()))?;
    if !metadata.is_file() {
        return Err(FirmwareInspectionError::InvalidZip);
    }
    if metadata.len() > MAX_ARCHIVE_BYTES {
        return Err(FirmwareInspectionError::ArchiveTooLarge);
    }

    let mut archive = ZipArchive::new(file).map_err(|_| FirmwareInspectionError::InvalidZip)?;
    if archive.len() > MAX_ENTRY_COUNT {
        return Err(FirmwareInspectionError::TooManyEntries);
    }

    let mut names = HashSet::with_capacity(archive.len());
    let mut total_uncompressed_size = 0_u64;
    let mut selected_indices = [None; 3];
    let selected_names = ["userdata.img", "system.img", "system_other.img"];

    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|_| FirmwareInspectionError::InvalidZip)?;
        let name = entry.name().to_owned();
        validate_entry_name(&name)?;
        if !names.insert(name.clone()) {
            return Err(FirmwareInspectionError::DuplicateEntryName);
        }

        let compressed_size = entry.compressed_size();
        let uncompressed_size = entry.size();
        validate_entry_sizes(compressed_size, uncompressed_size)?;
        total_uncompressed_size = total_uncompressed_size
            .checked_add(uncompressed_size)
            .ok_or(FirmwareInspectionError::TotalUncompressedSizeTooLarge)?;
        if total_uncompressed_size > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err(FirmwareInspectionError::TotalUncompressedSizeTooLarge);
        }

        if !entry.is_dir() {
            if let Some(selected_index) = selected_names
                .iter()
                .position(|candidate| *candidate == name)
            {
                selected_indices[selected_index] = Some(index);
            }
        }
    }

    let mut reports = Vec::with_capacity(selected_names.len());
    for (name, index) in selected_names.into_iter().zip(selected_indices) {
        match index {
            Some(index) => {
                let mut entry = archive
                    .by_index(index)
                    .map_err(|_| FirmwareInspectionError::SparseEntryReadFailed)?;
                let report =
                    inspect_sparse(&mut entry).map_err(FirmwareInspectionError::SparseParse)?;
                reports.push(SparseEntryInspection {
                    name: name.to_owned(),
                    present: true,
                    report: Some(report),
                });
            }
            None => reports.push(SparseEntryInspection {
                name: name.to_owned(),
                present: false,
                report: None,
            }),
        }
    }

    Ok(reports)
}

/// Verify every non-directory ZIP payload by streaming it to EOF.
///
/// The ZIP reader checks each entry's CRC-32 when EOF is reached. Data is discarded
/// in a fixed-size buffer: no archive entry is extracted or retained in memory.
/// This is intentionally separate from `inspect_zip_package`, because a full pass
/// can consume substantial CPU and I/O on multi-gigabyte firmware packages.
pub fn verify_zip_payload(
    path: &Path,
) -> Result<FirmwarePayloadVerification, FirmwareInspectionError> {
    let file = File::open(path).map_err(|error| FirmwareInspectionError::Io(error.to_string()))?;
    let metadata = file
        .metadata()
        .map_err(|error| FirmwareInspectionError::Io(error.to_string()))?;
    if !metadata.is_file() {
        return Err(FirmwareInspectionError::InvalidZip);
    }
    let archive_size = metadata.len();
    if archive_size > MAX_ARCHIVE_BYTES {
        return Err(FirmwareInspectionError::ArchiveTooLarge);
    }

    let mut archive = ZipArchive::new(file).map_err(|_| FirmwareInspectionError::InvalidZip)?;
    if archive.len() > MAX_ENTRY_COUNT {
        return Err(FirmwareInspectionError::TooManyEntries);
    }

    let mut verified_entries = 0_usize;
    let mut verified_uncompressed_bytes = 0_u64;
    let mut declared_total_uncompressed_bytes = 0_u64;
    let mut entry_names = HashSet::with_capacity(archive.len());
    let mut buffer = [0_u8; HASH_BUFFER_BYTES];

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| FirmwareInspectionError::PayloadEntryUnsupported)?;
        let name = entry.name().to_owned();
        validate_entry_name(&name)?;
        if !entry_names.insert(name) {
            return Err(FirmwareInspectionError::DuplicateEntryName);
        }

        let compressed_size = entry.compressed_size();
        let declared_size = entry.size();
        validate_entry_sizes(compressed_size, declared_size)?;

        declared_total_uncompressed_bytes = declared_total_uncompressed_bytes
            .checked_add(declared_size)
            .ok_or(FirmwareInspectionError::TotalUncompressedSizeTooLarge)?;
        if declared_total_uncompressed_bytes > MAX_TOTAL_UNCOMPRESSED_BYTES {
            return Err(FirmwareInspectionError::TotalUncompressedSizeTooLarge);
        }

        if entry.is_dir() {
            continue;
        }

        let mut entry_bytes = 0_u64;
        loop {
            let count = entry
                .read(&mut buffer)
                .map_err(|_| FirmwareInspectionError::PayloadIntegrityFailed)?;
            if count == 0 {
                break;
            }

            entry_bytes = entry_bytes
                .checked_add(count as u64)
                .ok_or(FirmwareInspectionError::PayloadEntryTooLarge)?;
            if entry_bytes > declared_size || entry_bytes > MAX_ENTRY_UNCOMPRESSED_BYTES {
                return Err(FirmwareInspectionError::PayloadEntryTooLarge);
            }

            verified_uncompressed_bytes = verified_uncompressed_bytes
                .checked_add(count as u64)
                .ok_or(FirmwareInspectionError::PayloadTotalTooLarge)?;
            if verified_uncompressed_bytes > MAX_TOTAL_UNCOMPRESSED_BYTES {
                return Err(FirmwareInspectionError::PayloadTotalTooLarge);
            }
        }

        if entry_bytes != declared_size {
            return Err(FirmwareInspectionError::PayloadSizeMismatch);
        }
        verified_entries += 1;
    }

    Ok(FirmwarePayloadVerification {
        verified_entries,
        verified_uncompressed_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        find_ascii_case_insensitive_collisions, inspect_xt2055_sparse_entries, inspect_zip_package,
        resolve_archive_references, sha256_reader, validate_entry_name, validate_entry_sizes,
        verify_zip_payload, FirmwareEntry, FirmwareInspectionError, MAX_ARCHIVE_BYTES,
        MAX_COMPRESSION_RATIO, MAX_FLASHFILE_XML_BYTES,
    };
    use std::collections::HashSet;
    use std::fs::{self, File};
    use std::io::{Cursor, Write};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use zip::write::FileOptions;
    use zip::{CompressionMethod, ZipWriter};

    static NEXT_ARCHIVE_ID: AtomicU64 = AtomicU64::new(0);

    fn inspect_test_archive(
        entries: &[(&str, &[u8])],
    ) -> Result<super::FirmwareInspection, FirmwareInspectionError> {
        let id = NEXT_ARCHIVE_ID.fetch_add(1, Ordering::Relaxed);
        let path: PathBuf = std::env::temp_dir().join(format!(
            "xt2055-flasher-test-{}-{id}.zip",
            std::process::id()
        ));
        let file = File::create(&path).expect("create test archive");
        let mut writer = ZipWriter::new(file);
        let options = FileOptions::default().compression_method(CompressionMethod::Stored);

        for (name, bytes) in entries {
            writer.start_file(*name, options).expect("start ZIP entry");
            writer.write_all(bytes).expect("write ZIP entry");
        }
        writer.finish().expect("finish ZIP archive");

        let result = inspect_zip_package(&path);
        fs::remove_file(path).expect("remove test archive");
        result
    }

    fn one_block_sparse_image() -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0xed26_ff3au32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes.extend_from_slice(&28_u16.to_le_bytes());
        bytes.extend_from_slice(&12_u16.to_le_bytes());
        bytes.extend_from_slice(&4096_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes());
        bytes.extend_from_slice(&0_u32.to_le_bytes());
        bytes.extend_from_slice(&0xcac3_u16.to_le_bytes());
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u32.to_le_bytes());
        bytes.extend_from_slice(&12_u32.to_le_bytes());
        bytes
    }

    #[test]
    fn inspects_only_allowlisted_sparse_images_without_extracting() {
        let id = NEXT_ARCHIVE_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "xt2055-flasher-sparse-test-{}-{id}.zip",
            std::process::id()
        ));
        let file = File::create(&path).expect("create test archive");
        let mut writer = ZipWriter::new(file);
        let options = FileOptions::default().compression_method(CompressionMethod::Stored);
        let sparse = one_block_sparse_image();
        for name in ["userdata.img", "system.img", "system_other.img"] {
            writer
                .start_file(name, options)
                .expect("start sparse entry");
            writer.write_all(&sparse).expect("write sparse entry");
        }
        writer.finish().expect("finish archive");

        let result = inspect_xt2055_sparse_entries(&path);
        fs::remove_file(path).expect("remove test archive");
        let reports = result.expect("inspect sparse entries");
        assert_eq!(reports.len(), 3);
        assert!(reports.iter().all(|entry| entry.present));
        assert!(reports.iter().all(|entry| {
            entry
                .report
                .as_ref()
                .is_some_and(|report| report.logical_size == 4096 && report.dont_care_blocks == 1)
        }));
    }

    #[test]
    fn verifies_all_payloads_without_extracting_them() {
        let id = NEXT_ARCHIVE_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "xt2055-flasher-verify-test-{}-{id}.zip",
            std::process::id()
        ));
        let file = File::create(&path).expect("create test archive");
        let mut writer = ZipWriter::new(file);
        let options = FileOptions::default().compression_method(CompressionMethod::Stored);
        writer.start_file("boot.img", options).expect("start entry");
        writer.write_all(b"boot payload").expect("write entry");
        writer
            .start_file("system.img", options)
            .expect("start entry");
        writer.write_all(b"system payload").expect("write entry");
        writer.finish().expect("finish archive");

        let result = verify_zip_payload(&path);
        fs::remove_file(path).expect("remove test archive");
        let report = result.expect("verify payloads");
        assert_eq!(report.verified_entries, 2);
        assert_eq!(report.verified_uncompressed_bytes, 26);
    }

    #[test]
    fn rejects_payload_with_corrupted_central_directory_crc() {
        let id = NEXT_ARCHIVE_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "xt2055-flasher-corrupt-test-{}-{id}.zip",
            std::process::id()
        ));
        let file = File::create(&path).expect("create test archive");
        let mut writer = ZipWriter::new(file);
        writer
            .start_file(
                "boot.img",
                FileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .expect("start entry");
        writer.write_all(b"boot payload").expect("write entry");
        writer.finish().expect("finish archive");

        let mut bytes = fs::read(&path).expect("read archive");
        let central_signature = [0x50, 0x4b, 0x01, 0x02];
        let central = bytes
            .windows(4)
            .position(|window| window == central_signature)
            .expect("central directory header");
        bytes[central + 16] ^= 0x01;
        fs::write(&path, bytes).expect("corrupt central directory CRC");

        let result = verify_zip_payload(&path);
        fs::remove_file(path).expect("remove test archive");
        assert_eq!(result, Err(FirmwareInspectionError::PayloadIntegrityFailed));
    }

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
    fn flashfile_xml_limit_matches_parser_limit() {
        assert_eq!(MAX_FLASHFILE_XML_BYTES, 4 * 1024 * 1024);
    }

    #[test]
    fn resolves_manifest_references_with_exact_case_and_preserves_order() {
        let available = HashSet::from(["boot.img", "system.img"]);
        let references = vec![
            "system.img".to_owned(),
            "Boot.img".to_owned(),
            "boot.img".to_owned(),
            "missing.img".to_owned(),
        ];

        let (present, missing) = resolve_archive_references(&references, &available);

        assert_eq!(present, vec!["system.img", "boot.img"]);
        assert_eq!(missing, vec!["Boot.img", "missing.img"]);
    }

    #[test]
    fn reports_flashfile_references_present_and_missing_in_archive() {
        let xml = br#"<flashfile><step filename="images/boot.img"/><step filename="images/vendor.img"/></flashfile>"#;
        let report = inspect_test_archive(&[("flashfile.xml", xml), ("images/boot.img", b"boot")])
            .expect("inspect archive");

        let manifest = report.flashfile.expect("manifest report");
        assert_eq!(manifest.present_files, ["images/boot.img"]);
        assert_eq!(manifest.missing_files, ["images/vendor.img"]);
    }

    #[test]
    fn reports_scatter_download_images_present_and_missing() {
        let scatter = b"platform: MT6765\nproject: blackjack_64\nstorage: EMMC\n- partition_index: SYS0\n  partition_name: boot_a\n  file_name: boot.img\n  is_download: true\n  type: NORMAL_ROM\n- partition_index: SYS1\n  partition_name: vendor_a\n  file_name: vendor.img\n  is_download: true\n  type: EXT4_IMG\n- partition_index: SYS2\n  partition_name: nvram\n  file_name: NONE\n  is_download: false\n  type: NORMAL_ROM\n";
        let report = inspect_test_archive(&[
            ("MT6765_Android_scatter.txt", scatter),
            ("boot.img", b"boot payload"),
        ])
        .expect("inspect scatter archive");

        let scatter_report = report.scatter.expect("scatter report");
        assert_eq!(scatter_report.manifest.platform.as_deref(), Some("MT6765"));
        assert_eq!(
            scatter_report.manifest.project.as_deref(),
            Some("blackjack_64")
        );
        assert_eq!(scatter_report.manifest.partitions.len(), 3);
        assert_eq!(scatter_report.present_files, ["boot.img"]);
        assert_eq!(scatter_report.missing_files, ["vendor.img"]);
        assert_eq!(scatter_report.partition_files.len(), 2);
        assert_eq!(scatter_report.partition_files[0].partition_name, "boot_a");
        assert_eq!(scatter_report.partition_files[0].file_name, "boot.img");
        assert!(scatter_report.partition_files[0].present);
        assert_eq!(
            scatter_report.partition_files[0].referenced_by_partitions,
            1
        );
        assert_eq!(scatter_report.partition_files[1].partition_name, "vendor_a");
        assert!(!scatter_report.partition_files[1].present);
    }

    #[test]
    fn preserves_shared_scatter_image_references_per_partition() {
        let scatter = b"platform: MT6765\nproject: blackjack_64\nstorage: EMMC\n- partition_index: SYS0\n  partition_name: boot_a\n  file_name: boot.img\n  is_download: true\n  type: NORMAL_ROM\n- partition_index: SYS1\n  partition_name: boot_b\n  file_name: boot.img\n  is_download: true\n  type: NORMAL_ROM\n";
        let report = inspect_test_archive(&[
            ("MT6765_Android_scatter.txt", scatter),
            ("boot.img", b"shared boot payload"),
        ])
        .expect("inspect archive with shared image");
        let scatter_report = report.scatter.expect("scatter report");

        assert_eq!(scatter_report.present_files, ["boot.img", "boot.img"]);
        assert!(scatter_report.missing_files.is_empty());
        assert_eq!(scatter_report.partition_files.len(), 2);
        assert!(scatter_report
            .partition_files
            .iter()
            .all(|reference| { reference.present && reference.referenced_by_partitions == 2 }));
        assert_eq!(scatter_report.partition_files[0].partition_name, "boot_a");
        assert_eq!(scatter_report.partition_files[1].partition_name, "boot_b");
    }

    #[test]
    fn rejects_multiple_scatter_manifest_candidates() {
        let scatter = b"- partition_index: SYS0\n  partition_name: boot\n  file_name: boot.img\n  is_download: true\n";
        let result = inspect_test_archive(&[
            ("MT6765_Android_scatter.txt", scatter),
            ("nested/OTHER_ANDROID_SCATTER.TXT", scatter),
        ]);
        assert_eq!(
            result,
            Err(FirmwareInspectionError::AmbiguousScatterManifest)
        );
    }

    #[test]
    fn rejects_invalid_scatter_manifest_in_archive() {
        let result = inspect_test_archive(&[("MT6765_Android_scatter.txt", b"platform: MT6765\n")]);
        assert_eq!(
            result,
            Err(FirmwareInspectionError::ScatterParse(
                crate::scatter::ScatterParseError::MissingPartitions
            ))
        );
    }

    #[test]
    fn rejects_multiple_flashfile_manifest_candidates() {
        let result = inspect_test_archive(&[
            ("one/flashfile.xml", b"<flashfile/>"),
            ("two/FLASHFILE.XML", b"<flashfile/>"),
        ]);
        assert_eq!(
            result,
            Err(FirmwareInspectionError::AmbiguousFlashfileManifest)
        );
    }

    #[test]
    fn rejects_duplicate_archive_entry_names() {
        let result = inspect_test_archive(&[
            ("images/boot.img", b"first"),
            ("images/boot.img", b"second"),
        ]);
        assert_eq!(result, Err(FirmwareInspectionError::DuplicateEntryName));
    }

    #[test]
    fn archive_without_flashfile_manifest_remains_inspectable() {
        let report = inspect_test_archive(&[("readme.txt", b"firmware package")])
            .expect("inspect archive without manifest");
        assert!(report.flashfile.is_none());
        assert!(report.scatter.is_none());
    }

    #[test]
    fn rejects_flashfile_manifest_over_decompression_limit() {
        let xml = vec![b' '; MAX_FLASHFILE_XML_BYTES as usize + 1];
        let result = inspect_test_archive(&[("flashfile.xml", &xml)]);
        assert_eq!(result, Err(FirmwareInspectionError::FlashfileTooLarge));
    }

    #[test]
    fn accepts_normal_archive_entry_names() {
        assert!(validate_entry_name("flashfile.xml").is_ok());
        assert!(validate_entry_name("images/boot.img").is_ok());
        assert!(validate_entry_name("images/").is_ok());
    }

    #[test]
    fn rejects_unsafe_archive_entry_names() {
        for name in [
            "../outside.txt",
            "images/../../outside.txt",
            "/absolute/path",
            "\\absolute\\path",
            "C:/outside.txt",
            "images/boot.img:stream",
            "images/./boot.img",
            "images//boot.img",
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
    fn reports_ascii_case_insensitive_archive_path_collisions() {
        let entries = vec![
            FirmwareEntry {
                name: "Images/Boot.img".to_owned(),
                compressed_size: 1,
                uncompressed_size: 1,
                crc32: 0,
                is_directory: false,
            },
            FirmwareEntry {
                name: "images/boot.img".to_owned(),
                compressed_size: 1,
                uncompressed_size: 1,
                crc32: 0,
                is_directory: false,
            },
            FirmwareEntry {
                name: "vendor.img".to_owned(),
                compressed_size: 1,
                uncompressed_size: 1,
                crc32: 0,
                is_directory: false,
            },
        ];
        assert_eq!(
            find_ascii_case_insensitive_collisions(&entries),
            vec![vec![
                "Images/Boot.img".to_owned(),
                "images/boot.img".to_owned()
            ]]
        );
    }

    #[test]
    fn reports_case_collisions_from_real_zip_inventory() {
        let report =
            inspect_test_archive(&[("Images/Boot.img", b"upper"), ("images/boot.img", b"lower")])
                .expect("inspect archive with case-colliding paths");

        assert_eq!(
            report.case_insensitive_collisions,
            vec![vec![
                "Images/Boot.img".to_owned(),
                "images/boot.img".to_owned()
            ]]
        );
    }

    #[test]
    fn scatter_resolution_does_not_fall_back_to_case_insensitive_match() {
        let scatter = b"platform: MT6765\nproject: blackjack_64\nstorage: EMMC\n- partition_index: SYS0\n  partition_name: boot_a\n  file_name: boot.img\n  is_download: true\n  type: NORMAL_ROM\n";
        let report = inspect_test_archive(&[
            ("MT6765_Android_scatter.txt", scatter),
            ("Boot.img", b"different case"),
        ])
        .expect("inspect case-mismatched Scatter reference");
        let scatter_report = report.scatter.expect("scatter report");

        assert!(scatter_report.present_files.is_empty());
        assert_eq!(scatter_report.missing_files, ["boot.img"]);
        assert_eq!(report.case_insensitive_collisions.len(), 0);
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
