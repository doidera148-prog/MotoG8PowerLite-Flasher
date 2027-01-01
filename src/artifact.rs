//! Offline, read-only inspection of candidate MediaTek artifacts.
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

const MAX_ARTIFACT_BYTES: u64 = 128 * 1024 * 1024;
const MARKERS: &[(&[u8], &str)] = &[
    (b"MTK_DOWNLOAD_AGENT", "MTK_DOWNLOAD_AGENT"),
    (b"MTK_AllInOne_DA", "MTK_AllInOne_DA"),
    (b"DA_PL_NO_CERT", "DA_PL_NO_CERT"),
    (b"MTK_DA_V5", "MTK_DA_V5"),
    (b"XFLASH", "XFLASH"),
    (b"MT6765", "MT6765"),
    (b"MT6768", "MT6768"),
    (b"Preloader", "Preloader"),
    (b"- general:", "scatter_general_section"),
    (b"partition_index:", "scatter_partition_index"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactMarkerOffset {
    pub marker: &'static str,
    pub offset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactReport {
    pub file_size: u64,
    pub sha256: String,
    /// The digest covers every byte read from the inspected file.
    pub digest_scope: &'static str,
    /// File provenance is not established by local static inspection.
    pub provenance_status: &'static str,
    pub header_hex: String,
    pub detected_format: &'static str,
    pub classification: &'static str,
    pub artifact_kind: &'static str,
    pub platform_markers: Vec<&'static str>,
    pub marker_offsets: Vec<ArtifactMarkerOffset>,
    pub compatibility: &'static str,
    /// Structural validation is deliberately not attempted by this static inspector.
    pub structural_validation: &'static str,
    pub hwcode_verified: bool,
    pub device_compatibility_verified: bool,
    pub service_authorization_verified: bool,
    pub artifact_executed: bool,
}

pub fn inspect_artifact(path: &Path) -> io::Result<ArtifactReport> {
    let mut file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    if metadata.len() > MAX_ARTIFACT_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "artifact exceeds inspection size limit",
        ));
    }

    let mut header = [0_u8; 64];
    let mut header_len = 0;
    while header_len < header.len() {
        let count = file.read(&mut header[header_len..])?;
        if count == 0 {
            break;
        }
        header_len += count;
    }
    let header = &header[..header_len];
    let mut hasher = Sha256::new();
    hasher.update(header);

    let mut found = Vec::new();
    let mut marker_offsets = Vec::new();
    let mut carry = Vec::new();
    let max_marker_len = MARKERS
        .iter()
        .map(|(marker, _)| marker.len())
        .max()
        .unwrap_or(1);
    let mut buffer = [0_u8; 64 * 1024];
    let mut file_size = header_len as u64;

    let mut scan = |bytes: &[u8], base_offset: u64| {
        for (marker, label) in MARKERS {
            if !found.contains(label) {
                if let Some(position) = bytes
                    .windows(marker.len())
                    .position(|window| window == *marker)
                {
                    found.push(*label);
                    marker_offsets.push(ArtifactMarkerOffset {
                        marker: label,
                        offset: base_offset + position as u64,
                    });
                }
            }
        }
    };
    scan(header, 0);
    let carry_len = max_marker_len.saturating_sub(1).min(header.len());
    carry.extend_from_slice(&header[header.len() - carry_len..]);

    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        let searchable_base_offset = file_size.saturating_sub(carry.len() as u64);
        let next_file_size = file_size
            .checked_add(count as u64)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "artifact size overflow"))?;
        if next_file_size > MAX_ARTIFACT_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "artifact exceeds inspection size limit",
            ));
        }
        file_size = next_file_size;
        let chunk = &buffer[..count];
        hasher.update(chunk);
        let mut searchable = Vec::with_capacity(carry.len() + chunk.len());
        searchable.extend_from_slice(&carry);
        searchable.extend_from_slice(chunk);
        scan(&searchable, searchable_base_offset);
        let keep = max_marker_len.saturating_sub(1).min(searchable.len());
        carry.clear();
        carry.extend_from_slice(&searchable[searchable.len() - keep..]);
    }

    let sha256 = format!("{:x}", hasher.finalize());
    let header_hex = header
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<Vec<_>>()
        .join(" ");
    let detected_format = if header.starts_with(b"MZ") {
        "PE/DOS executable header"
    } else if header.starts_with(b"\x7fELF") {
        "ELF executable header"
    } else if header.starts_with(b"PK\x03\x04") {
        "ZIP archive"
    } else if header.starts_with(b"ANDR") {
        "Android boot image-like header"
    } else if header.starts_with(b"\x3a\xff\x26\xed") {
        "Android Sparse image"
    } else {
        "Raw/unknown binary"
    };

    let has_scatter_markers =
        found.contains(&"scatter_general_section") && found.contains(&"scatter_partition_index");
    let is_auth_candidate = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("auth"));
    let has_da_marker = found.iter().any(|marker| {
        matches!(
            *marker,
            "MTK_DOWNLOAD_AGENT" | "MTK_AllInOne_DA" | "DA_PL_NO_CERT" | "MTK_DA_V5" | "XFLASH"
        )
    });
    let has_preloader_marker = found.contains(&"Preloader");
    let artifact_kind = if has_da_marker {
        "download_agent_candidate_unverified"
    } else if has_scatter_markers {
        "mediatek_scatter_candidate"
    } else if is_auth_candidate {
        "authorization_file_candidate_unverified"
    } else if has_preloader_marker {
        "preloader_candidate_unverified"
    } else {
        "unknown_artifact"
    };
    let classification = if has_da_marker {
        "possible_download_agent_marker"
    } else if has_preloader_marker {
        "possible_preloader_marker"
    } else {
        match detected_format {
            "PE/DOS executable header" | "ELF executable header" => "executable_container",
            "ZIP archive" => "archive",
            "Android boot image-like header" | "Android Sparse image" => "firmware_image",
            _ => "unclassified",
        }
    };

    Ok(ArtifactReport {
        file_size,
        sha256,
        digest_scope: "entire_file",
        provenance_status: "not_established",
        header_hex,
        detected_format,
        classification,
        artifact_kind,
        platform_markers: found,
        marker_offsets,
        compatibility: "Marcadores textuais são indícios, não validação estrutural. Não comprovam DA, HWCODE, autenticação ou compatibilidade XT2055-2.",
        structural_validation: "not_performed",
        hwcode_verified: false,
        device_compatibility_verified: false,
        service_authorization_verified: false,
        artifact_executed: false,
    })
}

#[cfg(test)]
mod tests {
    use super::{inspect_artifact, ArtifactReport};
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn assert_unverified(report: &ArtifactReport) {
        assert_eq!(report.digest_scope, "entire_file");
        assert_eq!(report.provenance_status, "not_established");
        assert_eq!(report.structural_validation, "not_performed");
        assert!(!report.hwcode_verified);
        assert!(!report.device_compatibility_verified);
        assert!(!report.service_authorization_verified);
        assert!(!report.artifact_executed);
    }

    fn temp_file(contents: &[u8]) -> std::path::PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("xt2055-artifact-{unique}.bin"));
        fs::write(&path, contents).expect("write fixture");
        path
    }

    #[test]
    fn hashes_and_classifies_a_candidate_without_executing_it() {
        let path = temp_file(b"MZcandidate");
        let report = inspect_artifact(&path).expect("inspect fixture");
        fs::remove_file(path).expect("remove fixture");
        assert_eq!(report.file_size, 11);
        assert_eq!(report.detected_format, "PE/DOS executable header");
        assert_eq!(report.classification, "executable_container");
        assert_unverified(&report);
        assert_eq!(
            report.sha256,
            "28524564edda1b108470ea68cd2b6a5d56fd4f5c401aa1d236c141a7a6d5831d"
        );
    }

    #[test]
    fn detects_da_marker_across_read_chunk_boundary() {
        let mut contents = vec![b'A'; 64 + 65_530];
        contents.extend_from_slice(b"MTK_AllInOne_DA");
        let path = temp_file(&contents);
        let report = inspect_artifact(&path).expect("inspect fixture");
        fs::remove_file(path).expect("remove fixture");
        assert_eq!(report.classification, "possible_download_agent_marker");
        assert!(report.platform_markers.contains(&"MTK_AllInOne_DA"));
        assert_eq!(report.marker_offsets[0].offset, (64 + 65_530) as u64);
        assert!(!report.hwcode_verified);
        assert!(!report.device_compatibility_verified);
        assert!(!report.service_authorization_verified);
        assert!(!report.artifact_executed);
    }

    #[test]
    fn detects_da_marker_split_between_header_and_first_chunk() {
        let mut contents = vec![b'A'; 60];
        contents.extend_from_slice(b"MTK_AllInOne_DA");
        let path = temp_file(&contents);
        let report = inspect_artifact(&path).expect("inspect fixture");
        fs::remove_file(path).expect("remove fixture");
        assert_eq!(report.classification, "possible_download_agent_marker");
        assert!(report.platform_markers.contains(&"MTK_AllInOne_DA"));
        assert_eq!(report.marker_offsets[0].offset, 60);
    }

    #[test]
    fn identifies_scatter_from_multiple_structural_text_markers() {
        let path = temp_file(b"- general:\n  platform: MTK\n- partition_index: SYS0\n");
        let report = inspect_artifact(&path).expect("inspect scatter fixture");
        fs::remove_file(path).expect("remove fixture");
        assert_eq!(report.artifact_kind, "mediatek_scatter_candidate");
        assert_unverified(&report);
    }

    #[test]
    fn auth_extension_is_only_reported_as_an_unverified_candidate() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("xt2055-auth-{unique}.auth"));
        fs::write(&path, b"synthetic auth fixture").expect("write fixture");
        let report = inspect_artifact(&path).expect("inspect auth fixture");
        fs::remove_file(path).expect("remove fixture");
        assert_eq!(
            report.artifact_kind,
            "authorization_file_candidate_unverified"
        );
        assert_unverified(&report);
    }

    #[test]
    fn empty_file_has_the_standard_sha256_and_no_markers() {
        let path = temp_file(b"");
        let report = inspect_artifact(&path).expect("inspect empty fixture");
        fs::remove_file(path).expect("remove fixture");
        assert_eq!(report.file_size, 0);
        assert_eq!(
            report.sha256,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert!(report.platform_markers.is_empty());
        assert!(report.marker_offsets.is_empty());
        assert_eq!(report.detected_format, "Raw/unknown binary");
        assert_unverified(&report);
    }

    #[test]
    fn records_independent_offsets_for_multiple_markers() {
        let path = temp_file(b"MT6765--XFLASH");
        let report = inspect_artifact(&path).expect("inspect multi-marker fixture");
        fs::remove_file(path).expect("remove fixture");
        assert!(report.platform_markers.contains(&"MT6765"));
        assert!(report.platform_markers.contains(&"XFLASH"));
        assert!(report
            .marker_offsets
            .iter()
            .any(|entry| entry.marker == "MT6765" && entry.offset == 0));
        assert!(report
            .marker_offsets
            .iter()
            .any(|entry| entry.marker == "XFLASH" && entry.offset == 8));
    }

    #[test]
    fn rejects_files_above_the_inspection_limit() {
        let path = temp_file(&[]);
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .expect("open fixture");
        file.set_len(128 * 1024 * 1024 + 1).expect("extend fixture");
        let result = inspect_artifact(&path);
        fs::remove_file(path).expect("remove fixture");
        assert!(result.is_err());
    }
}
