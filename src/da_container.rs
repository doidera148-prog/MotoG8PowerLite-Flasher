//! Strict, offline inspection of MediaTek DADA Download Agent containers.
//! Metadata only: never extracts, executes, uploads, or authenticates a DA.

const DADA_MAGIC: [u8; 2] = [0xDA, 0xDA];
const HEADER_SCAN_LIMIT: usize = 0x20_000;
const ENTRY_HEADER_SIZE: usize = 20;
const SECTION_RECORD_SIZE: usize = 20;
const MAX_SECTIONS_PER_ENTRY: usize = 10;
const MAX_ARTIFACT_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DaContainerError {
    EmptyAllowlist,
    InputTooLarge,
    NoContainerEntry,
    NoExactHardwareMatch,
    TruncatedEntryHeader {
        offset: usize,
    },
    InvalidSectionCount {
        offset: usize,
        count: u16,
    },
    TruncatedSectionTable {
        offset: usize,
    },
    InvalidSection {
        entry_offset: usize,
        section_index: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaSectionMetadata {
    pub file_offset: u32,
    pub file_size: u32,
    pub load_address: u32,
    pub signature_size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaEntryMetadata {
    pub entry_offset: usize,
    pub hw_code: u16,
    pub hw_sub_code: u16,
    pub section_count: u16,
    pub sections: Vec<DaSectionMetadata>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DaContainerReport {
    pub file_size: usize,
    pub matched_hw_codes: Vec<u16>,
    pub entries: Vec<DaEntryMetadata>,
    pub signature_validation: &'static str,
    pub device_compatibility: &'static str,
    pub artifact_executed: bool,
}

/// Parse a DADA container using only explicitly supplied hardware identifiers.
/// For XT2055-2, callers may pass [0x0766, 0x6765]; no generic fallback is used.
pub fn inspect_da_container_bytes(
    data: &[u8],
    accepted_hw_codes: &[u16],
) -> Result<DaContainerReport, DaContainerError> {
    if accepted_hw_codes.is_empty() {
        return Err(DaContainerError::EmptyAllowlist);
    }
    if data.len() > MAX_ARTIFACT_BYTES {
        return Err(DaContainerError::InputTooLarge);
    }

    let scan_end = data.len().min(HEADER_SCAN_LIMIT);
    let mut saw_entry = false;
    let mut entries = Vec::new();
    let mut matched_hw_codes = Vec::new();
    let mut offset = 0usize;

    while offset + 2 <= scan_end {
        if data[offset..offset + 2] != DADA_MAGIC {
            offset += 2;
            continue;
        }
        saw_entry = true;

        let header_end = offset
            .checked_add(ENTRY_HEADER_SIZE)
            .ok_or(DaContainerError::TruncatedEntryHeader { offset })?;
        if header_end > data.len() {
            return Err(DaContainerError::TruncatedEntryHeader { offset });
        }

        let hw_code = read_u16_le(data, offset + 2);
        if !accepted_hw_codes.contains(&hw_code) {
            offset += 2;
            continue;
        }
        let hw_sub_code = read_u16_le(data, offset + 4);
        let section_count = read_u16_le(data, offset + 18);
        if section_count == 0 || usize::from(section_count) > MAX_SECTIONS_PER_ENTRY {
            return Err(DaContainerError::InvalidSectionCount {
                offset,
                count: section_count,
            });
        }

        let table_size = usize::from(section_count)
            .checked_mul(SECTION_RECORD_SIZE)
            .ok_or(DaContainerError::TruncatedSectionTable { offset })?;
        let table_end = header_end
            .checked_add(table_size)
            .ok_or(DaContainerError::TruncatedSectionTable { offset })?;
        if table_end > data.len() {
            return Err(DaContainerError::TruncatedSectionTable { offset });
        }

        let mut sections = Vec::with_capacity(usize::from(section_count));
        for section_index in 0..usize::from(section_count) {
            let record = header_end + section_index * SECTION_RECORD_SIZE;
            let file_offset = read_u32_le(data, record);
            let file_size = read_u32_le(data, record + 4);
            let load_address = read_u32_le(data, record + 8);
            let signature_size = read_u32_le(data, record + 12);
            let payload_start =
                usize::try_from(file_offset).map_err(|_| DaContainerError::InvalidSection {
                    entry_offset: offset,
                    section_index,
                })?;
            let payload_len =
                usize::try_from(file_size).map_err(|_| DaContainerError::InvalidSection {
                    entry_offset: offset,
                    section_index,
                })?;
            let payload_end =
                payload_start
                    .checked_add(payload_len)
                    .ok_or(DaContainerError::InvalidSection {
                        entry_offset: offset,
                        section_index,
                    })?;

            if file_size == 0 || payload_end > data.len() || signature_size > file_size {
                return Err(DaContainerError::InvalidSection {
                    entry_offset: offset,
                    section_index,
                });
            }
            sections.push(DaSectionMetadata {
                file_offset,
                file_size,
                load_address,
                signature_size,
            });
        }

        matched_hw_codes.push(hw_code);
        entries.push(DaEntryMetadata {
            entry_offset: offset,
            hw_code,
            hw_sub_code,
            section_count,
            sections,
        });
        offset += 2;
    }

    if !saw_entry {
        return Err(DaContainerError::NoContainerEntry);
    }
    if entries.is_empty() {
        return Err(DaContainerError::NoExactHardwareMatch);
    }
    matched_hw_codes.sort_unstable();
    matched_hw_codes.dedup();

    Ok(DaContainerReport {
        file_size: data.len(),
        matched_hw_codes,
        entries,
        signature_validation: "not_performed",
        device_compatibility: "not_verified",
        artifact_executed: false,
    })
}

fn read_u16_le(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn read_u32_le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        data[offset],
        data[offset + 1],
        data[offset + 2],
        data[offset + 3],
    ])
}

#[cfg(test)]
mod tests {
    use super::{inspect_da_container_bytes, DaContainerError};

    fn fixture(hw_code: u16, file_offset: u32, payload: &[u8]) -> Vec<u8> {
        let mut data = vec![0u8; 40];
        data[0..2].copy_from_slice(&[0xDA, 0xDA]);
        data[2..4].copy_from_slice(&hw_code.to_le_bytes());
        data[4..6].copy_from_slice(&0u16.to_le_bytes());
        data[18..20].copy_from_slice(&1u16.to_le_bytes());
        data[20..24].copy_from_slice(&file_offset.to_le_bytes());
        data[24..28].copy_from_slice(&(payload.len() as u32).to_le_bytes());
        data[28..32].copy_from_slice(&0x0020_0000u32.to_le_bytes());
        let end = file_offset as usize + payload.len();
        if data.len() < end {
            data.resize(end, 0);
        }
        data[file_offset as usize..end].copy_from_slice(payload);
        data
    }

    #[test]
    fn parses_exact_xt2055_hwcode_and_section_metadata() {
        let data = fixture(0x0766, 40, b"synthetic-da-payload");
        let report = inspect_da_container_bytes(&data, &[0x0766, 0x6765]).expect("parse");
        assert_eq!(report.matched_hw_codes, vec![0x0766]);
        assert_eq!(report.entries[0].sections[0].file_offset, 40);
        assert_eq!(report.entries[0].sections[0].file_size, 20);
        assert_eq!(report.entries[0].sections[0].load_address, 0x0020_0000);
        assert_eq!(report.signature_validation, "not_performed");
        assert!(!report.artifact_executed);
    }

    #[test]
    fn rejects_other_chip_instead_of_generic_fallback() {
        let data = fixture(0x0707, 40, b"synthetic-da-payload");
        assert_eq!(
            inspect_da_container_bytes(&data, &[0x0766, 0x6765]),
            Err(DaContainerError::NoExactHardwareMatch)
        );
    }

    #[test]
    fn rejects_data_without_dada_entry() {
        assert_eq!(
            inspect_da_container_bytes(b"not a MediaTek container", &[0x0766]),
            Err(DaContainerError::NoContainerEntry)
        );
    }

    #[test]
    fn rejects_truncated_matching_entry_header() {
        assert_eq!(
            inspect_da_container_bytes(&[0xDA, 0xDA], &[0x0766]),
            Err(DaContainerError::TruncatedEntryHeader { offset: 0 })
        );
    }

    #[test]
    fn rejects_truncated_section_table() {
        let mut data = vec![0u8; 20];
        data[0..2].copy_from_slice(&[0xDA, 0xDA]);
        data[2..4].copy_from_slice(&0x0766u16.to_le_bytes());
        data[18..20].copy_from_slice(&1u16.to_le_bytes());
        assert_eq!(
            inspect_da_container_bytes(&data, &[0x0766]),
            Err(DaContainerError::TruncatedSectionTable { offset: 0 })
        );
    }

    #[test]
    fn accepts_mapped_mt6765_hardware_code() {
        let data = fixture(0x6765, 40, b"synthetic-da-payload");
        let report = inspect_da_container_bytes(&data, &[0x0766, 0x6765]).expect("parse");
        assert_eq!(report.matched_hw_codes, vec![0x6765]);
    }

    #[test]
    fn rejects_empty_allowlist() {
        assert_eq!(
            inspect_da_container_bytes(&[], &[]),
            Err(DaContainerError::EmptyAllowlist)
        );
    }

    #[test]
    fn rejects_section_outside_container() {
        let mut data = fixture(0x0766, 0x1000, b"short");
        data.truncate(40);
        assert_eq!(
            inspect_da_container_bytes(&data, &[0x0766]),
            Err(DaContainerError::InvalidSection {
                entry_offset: 0,
                section_index: 0
            })
        );
    }

    #[test]
    fn rejects_signature_larger_than_section() {
        let mut data = fixture(0x0766, 40, b"payload");
        data[32..36].copy_from_slice(&8u32.to_le_bytes());
        assert_eq!(
            inspect_da_container_bytes(&data, &[0x0766]),
            Err(DaContainerError::InvalidSection {
                entry_offset: 0,
                section_index: 0
            })
        );
    }

    #[test]
    fn rejects_zero_or_excessive_section_count() {
        let mut zero = fixture(0x0766, 40, b"payload");
        zero[18..20].copy_from_slice(&0u16.to_le_bytes());
        assert_eq!(
            inspect_da_container_bytes(&zero, &[0x0766]),
            Err(DaContainerError::InvalidSectionCount {
                offset: 0,
                count: 0
            })
        );

        let mut excessive = fixture(0x0766, 40, b"payload");
        excessive[18..20].copy_from_slice(&11u16.to_le_bytes());
        assert_eq!(
            inspect_da_container_bytes(&excessive, &[0x0766]),
            Err(DaContainerError::InvalidSectionCount {
                offset: 0,
                count: 11
            })
        );
    }
    #[test]
    fn parses_xt2055_da_observed_layout_fixture() {
        // Synthetic fixture pinning the metadata independently observed in
        // MT6765_moto_xt2055.bin; the proprietary DA payload is not vendored.
        let mut data = vec![0u8; 529_152];
        let entry = 108usize;
        data[entry..entry + 2].copy_from_slice(&[0xDA, 0xDA]);
        data[entry + 2..entry + 4].copy_from_slice(&0x6765u16.to_le_bytes());
        data[entry + 4..entry + 6].copy_from_slice(&0x8A00u16.to_le_bytes());
        data[entry + 18..entry + 20].copy_from_slice(&3u16.to_le_bytes());

        let sections = [
            (14_188u32, 624u32, 0x5000_0000u32, 0u32),
            (14_812, 216_984, 0x0020_0000, 216_728),
            (231_796, 297_356, 0x4000_0000, 297_100),
        ];
        for (index, (file_offset, file_size, load_address, signature_size)) in
            sections.into_iter().enumerate()
        {
            let record = entry + 20 + index * 20;
            data[record..record + 4].copy_from_slice(&file_offset.to_le_bytes());
            data[record + 4..record + 8].copy_from_slice(&file_size.to_le_bytes());
            data[record + 8..record + 12].copy_from_slice(&load_address.to_le_bytes());
            data[record + 12..record + 16].copy_from_slice(&signature_size.to_le_bytes());
        }

        let report = inspect_da_container_bytes(&data, &[0x0766, 0x6765])
            .expect("observed XT2055 DA layout");
        assert_eq!(report.file_size, 529_152);
        assert_eq!(report.entries.len(), 1);
        assert_eq!(report.entries[0].entry_offset, 108);
        assert_eq!(report.entries[0].hw_code, 0x6765);
        assert_eq!(report.entries[0].hw_sub_code, 0x8A00);
        assert_eq!(report.entries[0].section_count, 3);
        assert_eq!(report.entries[0].sections.len(), 3);
        assert_eq!(
            report.entries[0].sections,
            vec![
                super::DaSectionMetadata {
                    file_offset: 14_188,
                    file_size: 624,
                    load_address: 0x5000_0000,
                    signature_size: 0,
                },
                super::DaSectionMetadata {
                    file_offset: 14_812,
                    file_size: 216_984,
                    load_address: 0x0020_0000,
                    signature_size: 216_728,
                },
                super::DaSectionMetadata {
                    file_offset: 231_796,
                    file_size: 297_356,
                    load_address: 0x4000_0000,
                    signature_size: 297_100,
                },
            ]
        );
        assert_eq!(
            report.entries[0].sections[0].file_offset
                + report.entries[0].sections[0].file_size,
            report.entries[0].sections[1].file_offset
        );
        assert_eq!(
            report.entries[0].sections[1].file_offset
                + report.entries[0].sections[1].file_size,
            report.entries[0].sections[2].file_offset
        );
        assert_eq!(
            report.entries[0].sections[2].file_offset
                + report.entries[0].sections[2].file_size,
            report.file_size as u32
        );
        assert_eq!(report.signature_validation, "not_performed");
        assert_eq!(report.device_compatibility, "not_verified");
        assert!(!report.artifact_executed);
    }

}
