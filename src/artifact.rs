//! Offline, read-only inspection of candidate MediaTek artifacts.
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactReport {
    pub file_size: u64,
    pub sha256: String,
    pub header_hex: String,
    pub detected_format: &'static str,
    pub classification: &'static str,
    pub platform_markers: Vec<&'static str>,
    pub compatibility: &'static str,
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

    let mut header = [0_u8; 64];
    let header_len = file.read(&mut header)?;
    let header = &header[..header_len];

    let mut hasher = Sha256::new();
    hasher.update(header);
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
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

    let classification = match detected_format {
        "PE/DOS executable header" | "ELF executable header" => "executable_container",
        "ZIP archive" => "archive",
        "Android boot image-like header" | "Android Sparse image" => "firmware_image",
        _ => "unclassified",
    };

    Ok(ArtifactReport {
        file_size: metadata.len(),
        sha256,
        header_hex,
        detected_format,
        classification,
        platform_markers: Vec::new(),
        compatibility: "Não determinada: cabeçalho e hash não comprovam DA, HWCODE, autenticação ou compatibilidade XT2055-2.",
    })
}

#[cfg(test)]
mod tests {
    use super::inspect_artifact;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    #[test]
    fn hashes_and_classifies_a_candidate_without_executing_it() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("xt2055-artifact-{unique}.bin"));
        fs::write(&path, b"MZcandidate").expect("write fixture");

        let report = inspect_artifact(&path).expect("inspect fixture");
        fs::remove_file(path).expect("remove fixture");

        assert_eq!(report.file_size, 11);
        assert_eq!(report.detected_format, "PE/DOS executable header");
        assert_eq!(report.classification, "executable_container");
        assert_eq!(\n            report.sha256,\n            "28524564edda1b108470ea68cd2b6a5d56fd4f5c401aa1d236c141a7a6d5831d"\n        );
        assert!(report.compatibility.contains("Não determinada"));
    }
}
