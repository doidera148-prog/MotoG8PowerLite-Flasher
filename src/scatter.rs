//! Bounded, read-only parser for MediaTek scatter partition metadata.
//!
//! Parsed download flags are inventory data only. This module never constructs
//! Fastboot/SP Flash Tool commands and never authorizes device writes.

use std::collections::HashSet;
use std::str;

const MAX_SCATTER_BYTES: usize = 4 * 1024 * 1024;
const MAX_SCATTER_LINES: usize = 100_000;
const MAX_PARTITIONS: usize = 1_024;
const MAX_VALUE_BYTES: usize = 4 * 1024;
const MAX_PARTITION_NAME_BYTES: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScatterPartition {
    /// Scatter's opaque partition index (for example, SYS0).
    pub index: String,
    pub name: String,
    /// NONE is represented as None. This is an archive reference, not a path to open.
    pub file_name: Option<String>,
    /// The scatter's declared is_download flag; never an execution instruction.
    pub download: bool,
    pub partition_type: Option<String>,
    /// Declared partition capacity in bytes, parsed from the untrusted Scatter field.
    pub partition_size: Option<u64>,
    /// Declared physical start address in bytes; sentinel values are preserved as raw numbers.
    pub physical_start_addr: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScatterManifest {
    pub platform: Option<String>,
    pub project: Option<String>,
    pub storage: Option<String>,
    pub partitions: Vec<ScatterPartition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScatterParseError {
    InputTooLarge,
    InvalidUtf8,
    TooManyLines,
    TooManyPartitions,
    MissingPartitions,
    MalformedPartition,
    DuplicateField,
    DuplicatePartitionName,
    DuplicatePartitionIndex,
    InvalidPartitionName,
    InvalidDownloadFlag,
    UnsafeFileName,
    MetadataValueTooLarge,
    InvalidHexValue,
}

#[derive(Default)]
struct PartitionBuilder {
    index: Option<String>,
    name: Option<String>,
    file_name: Option<String>,
    file_name_seen: bool,
    download: Option<bool>,
    partition_type: Option<String>,
    partition_type_seen: bool,
    partition_size: Option<u64>,
    partition_size_seen: bool,
    physical_start_addr: Option<u64>,
    physical_start_addr_seen: bool,
}

impl PartitionBuilder {
    fn set_value(&mut self, key: &str, value: &str) -> Result<(), ScatterParseError> {
        let key = key.trim().to_ascii_lowercase();
        if key == "file_name" && value.bytes().any(|byte| byte.is_ascii_control()) {
            return Err(ScatterParseError::UnsafeFileName);
        }
        let value = clean_value(value)?;
        match key.as_str() {
            "partition_name" => set_once(&mut self.name, value),
            "file_name" => {
                if self.file_name_seen {
                    return Err(ScatterParseError::DuplicateField);
                }
                self.file_name_seen = true;
                if value.eq_ignore_ascii_case("none") {
                    self.file_name = None;
                } else {
                    validate_file_name(&value)?;
                    self.file_name = Some(value);
                }
                Ok(())
            }
            "is_download" => {
                if self.download.is_some() {
                    return Err(ScatterParseError::DuplicateField);
                }
                self.download = Some(match value.to_ascii_lowercase().as_str() {
                    "true" => true,
                    "false" => false,
                    _ => return Err(ScatterParseError::InvalidDownloadFlag),
                });
                Ok(())
            }
            "type" => {
                if self.partition_type_seen {
                    return Err(ScatterParseError::DuplicateField);
                }
                self.partition_type_seen = true;
                self.partition_type = Some(value);
                Ok(())
            }
            "partition_size" => {
                if self.partition_size_seen {
                    return Err(ScatterParseError::DuplicateField);
                }
                self.partition_size_seen = true;
                self.partition_size = Some(parse_hex_u64(&value)?);
                Ok(())
            }
            "physical_start_addr" => {
                if self.physical_start_addr_seen {
                    return Err(ScatterParseError::DuplicateField);
                }
                self.physical_start_addr_seen = true;
                self.physical_start_addr = Some(parse_hex_u64(&value)?);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn finish(self) -> Result<ScatterPartition, ScatterParseError> {
        let index = self.index.ok_or(ScatterParseError::MalformedPartition)?;
        let name = self.name.ok_or(ScatterParseError::MalformedPartition)?;
        let download = self.download.ok_or(ScatterParseError::MalformedPartition)?;

        if index.is_empty()
            || index.len() > MAX_PARTITION_NAME_BYTES
            || !index
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        {
            return Err(ScatterParseError::MalformedPartition);
        }
        if name.is_empty()
            || name.len() > MAX_PARTITION_NAME_BYTES
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        {
            return Err(ScatterParseError::InvalidPartitionName);
        }
        if download && self.file_name.is_none() {
            return Err(ScatterParseError::MalformedPartition);
        }

        Ok(ScatterPartition {
            index,
            name,
            file_name: self.file_name,
            download,
            partition_type: self.partition_type,
            partition_size: self.partition_size,
            physical_start_addr: self.physical_start_addr,
        })
    }
}

fn clean_value(value: &str) -> Result<String, ScatterParseError> {
    let value = value.trim().trim_matches('"').trim_matches('\'').trim();
    if value.len() > MAX_VALUE_BYTES || value.contains('\0') {
        return Err(ScatterParseError::MetadataValueTooLarge);
    }
    Ok(value.to_owned())
}

fn parse_hex_u64(value: &str) -> Result<u64, ScatterParseError> {
    let digits = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .ok_or(ScatterParseError::InvalidHexValue)?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(ScatterParseError::InvalidHexValue);
    }
    u64::from_str_radix(digits, 16).map_err(|_| ScatterParseError::InvalidHexValue)
}

fn set_once(target: &mut Option<String>, value: String) -> Result<(), ScatterParseError> {
    if target.is_some() {
        return Err(ScatterParseError::DuplicateField);
    }
    *target = Some(value);
    Ok(())
}

fn validate_file_name(value: &str) -> Result<(), ScatterParseError> {
    // Treat this strictly as a ZIP entry name, never as a host filesystem path.
    // Reject ambiguous separators/components and Windows drive/ADS syntax too.
    if value.is_empty()
        || value.contains('\\')
        || value.bytes().any(|byte| byte.is_ascii_control())
        || value.split('/').any(|component| {
            component.is_empty() || component == "." || component == ".." || component.contains(':')
        })
    {
        return Err(ScatterParseError::UnsafeFileName);
    }
    Ok(())
}
fn parse_header_value(
    line: &str,
    key: &str,
    target: &mut Option<String>,
) -> Result<(), ScatterParseError> {
    if let Some((field, value)) = line.split_once(':') {
        if field.trim().eq_ignore_ascii_case(key) {
            set_once(target, clean_value(value)?)?;
        }
    }
    Ok(())
}

/// Parse a bounded MediaTek scatter text into a read-only partition inventory.
///
/// Unknown fields are ignored. Each partition must provide partition_index,
/// partition_name and is_download. A downloadable entry must also reference a
/// non-NONE file_name. No archive entry is opened and no device operation is made.
pub fn parse_scatter(input: &[u8]) -> Result<ScatterManifest, ScatterParseError> {
    if input.len() > MAX_SCATTER_BYTES {
        return Err(ScatterParseError::InputTooLarge);
    }
    let text = str::from_utf8(input).map_err(|_| ScatterParseError::InvalidUtf8)?;

    let mut platform = None;
    let mut project = None;
    let mut storage = None;
    let mut current: Option<PartitionBuilder> = None;
    let mut partitions = Vec::new();
    let mut names = HashSet::new();
    let mut indexes = HashSet::new();
    let mut line_count = 0_usize;

    for raw_line in text.lines() {
        line_count += 1;
        if line_count > MAX_SCATTER_LINES {
            return Err(ScatterParseError::TooManyLines);
        }

        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let marker = line
            .strip_prefix('-')
            .map(str::trim)
            .and_then(|value| value.split_once(':'))
            .is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case("partition_index"));

        if marker {
            if let Some(builder) = current.take() {
                let partition = builder.finish()?;
                if !names.insert(partition.name.clone()) {
                    return Err(ScatterParseError::DuplicatePartitionName);
                }
                if !indexes.insert(partition.index.clone()) {
                    return Err(ScatterParseError::DuplicatePartitionIndex);
                }
                if partitions.len() >= MAX_PARTITIONS {
                    return Err(ScatterParseError::TooManyPartitions);
                }
                partitions.push(partition);
            }

            let value = line
                .strip_prefix('-')
                .and_then(|rest| rest.split_once(':').map(|(_, value)| value))
                .ok_or(ScatterParseError::MalformedPartition)?;
            current = Some(PartitionBuilder {
                index: Some(clean_value(value)?),
                ..PartitionBuilder::default()
            });
            continue;
        }

        if let Some(builder) = current.as_mut() {
            if let Some((key, value)) = line.split_once(':') {
                builder.set_value(key.trim(), value)?;
            }
        } else {
            parse_header_value(line, "platform", &mut platform)?;
            parse_header_value(line, "project", &mut project)?;
            parse_header_value(line, "storage", &mut storage)?;
        }
    }

    if let Some(builder) = current {
        let partition = builder.finish()?;
        if !names.insert(partition.name.clone()) {
            return Err(ScatterParseError::DuplicatePartitionName);
        }
        if !indexes.insert(partition.index.clone()) {
            return Err(ScatterParseError::DuplicatePartitionIndex);
        }
        if partitions.len() >= MAX_PARTITIONS {
            return Err(ScatterParseError::TooManyPartitions);
        }
        partitions.push(partition);
    }

    if partitions.is_empty() {
        return Err(ScatterParseError::MissingPartitions);
    }

    Ok(ScatterManifest {
        platform,
        project,
        storage,
        partitions,
    })
}

#[cfg(test)]
mod tests {
    use super::{parse_scatter, ScatterParseError};

    const SAMPLE: &str = "platform: MT6765\nproject: blackjack_64\nstorage: EMMC\n\n- partition_index: SYS0\n  partition_name: preloader\n  file_name: preloader_blackjack_64.bin\n  is_download: true\n  type: SV5_BL_BIN\n  partition_size: 0x40000\n  physical_start_addr: 0x0\n- partition_index: SYS1\n  partition_name: pgpt\n  file_name: NONE\n  is_download: false\n  type: NORMAL_ROM\n- partition_index: SYS2\n  partition_name: boot_a\n  file_name: boot.img\n  is_download: true\n  type: NORMAL_ROM\n";

    #[test]
    fn parses_header_and_partition_inventory_without_commands() {
        let manifest = parse_scatter(SAMPLE.as_bytes()).expect("valid scatter");
        assert_eq!(manifest.platform.as_deref(), Some("MT6765"));
        assert_eq!(manifest.project.as_deref(), Some("blackjack_64"));
        assert_eq!(manifest.storage.as_deref(), Some("EMMC"));
        assert_eq!(manifest.partitions.len(), 3);
        assert_eq!(manifest.partitions[0].name, "preloader");
        assert_eq!(
            manifest.partitions[0].file_name.as_deref(),
            Some("preloader_blackjack_64.bin")
        );
        assert!(manifest.partitions[0].download);
        assert_eq!(manifest.partitions[0].partition_size, Some(0x40000));
        assert_eq!(manifest.partitions[0].physical_start_addr, Some(0));
        assert_eq!(manifest.partitions[1].file_name, None);
        assert!(!manifest.partitions[1].download);
        assert_eq!(manifest.partitions[2].name, "boot_a");
    }

    #[test]
    fn rejects_empty_partition_index() {
        let input = b"- partition_index: \n  partition_name: boot\n  file_name: boot.img\n  is_download: true\n";
        assert_eq!(
            parse_scatter(input),
            Err(ScatterParseError::MalformedPartition)
        );
    }

    #[test]
    fn rejects_downloadable_partition_without_image() {
        let input = b"- partition_index: SYS0\n  partition_name: boot\n  file_name: NONE\n  is_download: true\n";
        assert_eq!(
            parse_scatter(input),
            Err(ScatterParseError::MalformedPartition)
        );
    }

    #[test]
    fn rejects_duplicate_partition_names_and_indexes() {
        let duplicate_name = b"- partition_index: SYS0\n  partition_name: boot_a\n  file_name: a.img\n  is_download: true\n- partition_index: SYS1\n  partition_name: boot_a\n  file_name: b.img\n  is_download: true\n";
        assert_eq!(
            parse_scatter(duplicate_name),
            Err(ScatterParseError::DuplicatePartitionName)
        );

        let duplicate_index = b"- partition_index: SYS0\n  partition_name: boot_a\n  file_name: a.img\n  is_download: true\n- partition_index: SYS0\n  partition_name: boot_b\n  file_name: b.img\n  is_download: true\n";
        assert_eq!(
            parse_scatter(duplicate_index),
            Err(ScatterParseError::DuplicatePartitionIndex)
        );
    }

    #[test]
    fn rejects_unsafe_file_references() {
        for value in [
            "../boot.img",
            "/boot.img",
            "C:/boot.img",
            "images\\boot.img",
            "images//boot.img",
            "images/./boot.img",
            "images/../boot.img",
            "images/",
            "images:stream/boot.img",
            "images/boot\t.img",
            "images/boot\r.img",
        ] {
            let input = format!(
                "- partition_index: SYS0\n  partition_name: boot\n  file_name: {value}\n  is_download: true\n"
            );
            assert_eq!(
                parse_scatter(input.as_bytes()),
                Err(ScatterParseError::UnsafeFileName)
            );
        }
    }

    #[test]
    fn rejects_invalid_download_flags_and_duplicate_fields() {
        let invalid_flag = b"- partition_index: SYS0\n  partition_name: boot\n  file_name: boot.img\n  is_download: maybe\n";
        assert_eq!(
            parse_scatter(invalid_flag),
            Err(ScatterParseError::InvalidDownloadFlag)
        );

        let duplicate_field = b"- partition_index: SYS0\n  partition_name: boot\n  partition_name: boot_b\n  file_name: boot.img\n  is_download: true\n";
        assert_eq!(
            parse_scatter(duplicate_field),
            Err(ScatterParseError::DuplicateField)
        );
    }

    #[test]
    fn rejects_malformed_scatter_partition_addresses() {
        let missing_prefix = b"- partition_index: SYS0\n  partition_name: boot\n  file_name: boot.img\n  is_download: true\n  partition_size: 2000000\n";
        assert_eq!(
            parse_scatter(missing_prefix),
            Err(ScatterParseError::InvalidHexValue)
        );

        let overflow = b"- partition_index: SYS0\n  partition_name: boot\n  file_name: boot.img\n  is_download: true\n  physical_start_addr: 0x10000000000000000\n";
        assert_eq!(
            parse_scatter(overflow),
            Err(ScatterParseError::InvalidHexValue)
        );
    }

    #[test]
    fn rejects_duplicate_partition_layout_fields() {
        let duplicate = b"- partition_index: SYS0\n  partition_name: boot\n  file_name: boot.img\n  is_download: true\n  partition_size: 0x2000000\n  partition_size: 0x2000000\n";
        assert_eq!(
            parse_scatter(duplicate),
            Err(ScatterParseError::DuplicateField)
        );
    }

    #[test]
    fn rejects_empty_and_oversized_inputs() {
        assert_eq!(
            parse_scatter(b"platform: MT6765\n"),
            Err(ScatterParseError::MissingPartitions)
        );
        let oversized = vec![b'x'; 4 * 1024 * 1024 + 1];
        assert_eq!(
            parse_scatter(&oversized),
            Err(ScatterParseError::InputTooLarge)
        );
    }
}
