//! Read-only comparison of device identity observations and firmware metadata.
//!
//! This evaluator is deliberately conservative. A metadata match is not proof of
//! firmware authenticity, Motorola authorization, bootloader acceptance, or flash safety.
//! This module has no transport access and cannot perform device operations.

use crate::firmware::FirmwareInspection;
use crate::{DeviceIdentity, FastbootIdentity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Match,
    Mismatch,
    Unknown,
    Warning,
    Information,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreflightDisposition {
    MetadataConsistent,
    Mismatch,
    Incomplete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreflightCheck {
    pub name: String,
    pub status: CheckStatus,
    pub expected: String,
    pub observed: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwarePreflightReport {
    pub disposition: PreflightDisposition,
    pub checks: Vec<PreflightCheck>,
    /// Always false: this crate does not authorize or execute firmware writes.
    pub write_operations_enabled: bool,
}

/// Return a value only when the property has exactly one non-empty observation.
///
/// Duplicate observations are ambiguous even when one value matches the expected
/// value. Treating the first item as authoritative could hide conflicting identity
/// data supplied by a malformed or future caller.
fn unique_property_value(identity: &DeviceIdentity, name: &str) -> Option<String> {
    let mut observations = identity
        .properties
        .iter()
        .filter(|observation| observation.property == name)
        .map(|observation| observation.value.trim());

    let value = observations.next()?;
    if value.is_empty() || observations.next().is_some() {
        return None;
    }

    Some(value.to_owned())
}

fn add_exact_check(
    checks: &mut Vec<PreflightCheck>,
    name: &str,
    expected: &str,
    observed: Option<String>,
    detail: &str,
) {
    let status = match observed.as_deref() {
        Some(value) if value.eq_ignore_ascii_case(expected) => CheckStatus::Match,
        Some(_) => CheckStatus::Mismatch,
        None => CheckStatus::Unknown,
    };
    checks.push(PreflightCheck {
        name: name.to_owned(),
        status,
        expected: expected.to_owned(),
        observed,
        detail: detail.to_owned(),
    });
}

fn add_information(
    checks: &mut Vec<PreflightCheck>,
    name: &str,
    expected: &str,
    observed: Option<String>,
    status: CheckStatus,
    detail: &str,
) {
    checks.push(PreflightCheck {
        name: name.to_owned(),
        status,
        expected: expected.to_owned(),
        observed,
        detail: detail.to_owned(),
    });
}

/// Compare allowlisted ADB identity observations with the XT2055-2 firmware metadata.
///
/// The result is an inventory/preflight assessment only. It must never be interpreted
/// as permission to flash, unlock, erase, or invoke a vendor authorization command.
pub fn evaluate_firmware_preflight(
    identity: &DeviceIdentity,
    firmware: &FirmwareInspection,
) -> FirmwarePreflightReport {
    let mut checks = Vec::new();

    add_exact_check(
        &mut checks,
        "Device manufacturer",
        "motorola",
        unique_property_value(identity, "ro.product.manufacturer"),
        "Manufacturer string from Android properties; not cryptographic device attestation.",
    );
    add_exact_check(
        &mut checks,
        "Device codename",
        "blackjack",
        unique_property_value(identity, "ro.product.device"),
        "Product codename expected for the target variant.",
    );
    add_exact_check(
        &mut checks,
        "Hardware SKU",
        "XT2055-2",
        unique_property_value(identity, "ro.boot.hardware.sku"),
        "Hardware SKU reported by ro.boot.hardware.sku; the product.hardware.sku property is not treated as the model SKU.",
    );
    add_exact_check(
        &mut checks,
        "MediaTek platform",
        "mt6765",
        unique_property_value(identity, "ro.board.platform"),
        "SoC platform reported by Android; family match alone does not prove package compatibility.",
    );

    let scatter = firmware.scatter.as_ref();
    add_exact_check(
        &mut checks,
        "Firmware Scatter platform",
        "MT6765",
        scatter.and_then(|report| report.manifest.platform.clone()),
        "Compared with the package's parsed Scatter metadata.",
    );
    add_exact_check(
        &mut checks,
        "Firmware Scatter project",
        "blackjack_64",
        scatter.and_then(|report| report.manifest.project.clone()),
        "Board/project identifier expected in the XT2055-2 package.",
    );
    add_exact_check(
        &mut checks,
        "Firmware storage",
        "EMMC",
        scatter.and_then(|report| report.manifest.storage.clone()),
        "Storage declaration from untrusted Scatter metadata.",
    );

    match scatter {
        Some(report) if !report.manifest.partitions.is_empty() => {
            let downloadable = report
                .manifest
                .partitions
                .iter()
                .filter(|partition| partition.download)
                .count();
            add_information(
                &mut checks,
                "Downloadable Scatter entries",
                "At least one inventory entry",
                Some(downloadable.to_string()),
                CheckStatus::Information,
                "The is_download flag is inventory metadata, never a flash instruction.",
            );
            if report.missing_files.is_empty() {
                add_information(
                    &mut checks,
                    "Scatter image references",
                    "All referenced downloadable images present",
                    Some(format!("{} present, 0 missing", report.present_files.len())),
                    CheckStatus::Match,
                    "Exact archive filename matches only; image contents and partition suitability are not validated.",
                );
            } else {
                add_information(
                    &mut checks,
                    "Scatter image references",
                    "All referenced downloadable images present",
                    Some(format!(
                        "{} present, {} missing",
                        report.present_files.len(),
                        report.missing_files.len()
                    )),
                    CheckStatus::Mismatch,
                    "At least one downloadable filename is absent from the archive.",
                );
            }
        }
        Some(_) => add_information(
            &mut checks,
            "Downloadable Scatter entries",
            "Non-empty partition inventory",
            Some("empty".to_owned()),
            CheckStatus::Mismatch,
            "The Scatter inventory contains no partitions.",
        ),
        None => add_information(
            &mut checks,
            "Scatter inventory",
            "A unique, parseable Scatter manifest",
            None,
            CheckStatus::Unknown,
            "No usable Scatter report is available.",
        ),
    }

    let signature = firmware
        .entries
        .iter()
        .find(|entry| !entry.is_directory && entry.name == "signature_frp");
    match signature {
        Some(entry) if entry.uncompressed_size == 256 => add_information(
            &mut checks,
            "signature_frp artifact",
            "256-byte package artifact",
            Some("present (256 bytes)".to_owned()),
            CheckStatus::Information,
            "Size and presence only. This does not validate the signature or authorize any operation.",
        ),
        Some(entry) => add_information(
            &mut checks,
            "signature_frp artifact",
            "256-byte package artifact",
            Some(format!("present ({} bytes)", entry.uncompressed_size)),
            CheckStatus::Warning,
            "Unexpected size; no signature operation is performed.",
        ),
        None => add_information(
            &mut checks,
            "signature_frp artifact",
            "256-byte package artifact",
            None,
            CheckStatus::Information,
            "Artifact not found at the exact archive root name; no authorization conclusion is possible.",
        ),
    }

    let lock_value = unique_property_value(identity, "ro.boot.flash.locked");
    let lock_status = match lock_value.as_deref() {
        Some("1") => CheckStatus::Information,
        Some("0") => CheckStatus::Warning,
        _ => CheckStatus::Unknown,
    };
    add_information(
        &mut checks,
        "Bootloader lock observation",
        "Reported locked state is informational only",
        lock_value,
        lock_status,
        "A locked state does not prove this package is accepted or that the vendor signature authorizes flashing.",
    );

    let vbmeta_value = unique_property_value(identity, "ro.boot.vbmeta.device_state");
    let vbmeta_status = match vbmeta_value.as_deref() {
        Some(value) if value.eq_ignore_ascii_case("locked") => CheckStatus::Information,
        Some(value) if value.eq_ignore_ascii_case("unlocked") => CheckStatus::Warning,
        _ => CheckStatus::Unknown,
    };
    add_information(
        &mut checks,
        "Verified Boot state observation",
        "Reported locked state is informational only",
        vbmeta_value,
        vbmeta_status,
        "This property is not a validation of the firmware package signature.",
    );

    let has_mismatch = checks
        .iter()
        .any(|check| check.status == CheckStatus::Mismatch);
    let has_unknown = checks
        .iter()
        .any(|check| check.status == CheckStatus::Unknown);
    let disposition = if has_mismatch {
        PreflightDisposition::Mismatch
    } else if has_unknown {
        PreflightDisposition::Incomplete
    } else {
        PreflightDisposition::MetadataConsistent
    };

    FirmwarePreflightReport {
        disposition,
        checks,
        write_operations_enabled: false,
    }
}

/// Evaluate package metadata while the handset is in bootloader Fastboot mode.
///
/// Fastboot exposes a product identifier and lock observation, but not the Android
/// properties needed to establish the exact XT2055-2 hardware SKU. Therefore this
/// report can never conclude full device compatibility from Fastboot alone.
pub fn evaluate_fastboot_firmware_preflight(
    identity: &FastbootIdentity,
    firmware: &FirmwareInspection,
) -> FirmwarePreflightReport {
    let mut checks = Vec::new();

    add_exact_check(
        &mut checks,
        "Fastboot product",
        "blackjack_64",
        identity.product.clone(),
        "Bootloader product identifier; this is not the XT2055-2 hardware SKU.",
    );

    let scatter = firmware.scatter.as_ref();
    add_exact_check(
        &mut checks,
        "Firmware Scatter platform",
        "MT6765",
        scatter.and_then(|report| report.manifest.platform.clone()),
        "Compared with untrusted package metadata.",
    );
    add_exact_check(
        &mut checks,
        "Firmware Scatter project",
        "blackjack_64",
        scatter.and_then(|report| report.manifest.project.clone()),
        "Board/project identifier from the package Scatter.",
    );
    add_exact_check(
        &mut checks,
        "Firmware storage",
        "EMMC",
        scatter.and_then(|report| report.manifest.storage.clone()),
        "Storage declaration from untrusted Scatter metadata.",
    );

    match scatter {
        Some(report) if !report.manifest.partitions.is_empty() => {
            let downloadable = report
                .manifest
                .partitions
                .iter()
                .filter(|item| item.download)
                .count();
            add_information(
                &mut checks,
                "Downloadable Scatter entries",
                "At least one inventory entry",
                Some(downloadable.to_string()),
                CheckStatus::Information,
                "Inventory only; is_download is never interpreted as a write instruction.",
            );
            let missing = report.missing_files.len();
            add_information(
                &mut checks,
                "Scatter image references",
                "All referenced downloadable images present",
                Some(format!("{} present, {missing} missing", report.present_files.len())),
                if missing == 0 { CheckStatus::Match } else { CheckStatus::Mismatch },
                "Archive filename presence only; image authenticity and partition suitability are not verified.",
            );
        }
        Some(_) => add_information(
            &mut checks,
            "Scatter inventory",
            "Non-empty partition inventory",
            Some("empty".to_owned()),
            CheckStatus::Mismatch,
            "The parsed Scatter contains no partitions.",
        ),
        None => add_information(
            &mut checks,
            "Scatter inventory",
            "A unique, parseable Scatter manifest",
            None,
            CheckStatus::Unknown,
            "No usable Scatter report is available.",
        ),
    }

    let lock_status = match identity.unlocked.as_deref() {
        Some("no" | "false" | "0") => CheckStatus::Information,
        Some("yes" | "true" | "1") => CheckStatus::Warning,
        _ => CheckStatus::Unknown,
    };
    add_information(
        &mut checks,
        "Bootloader unlock observation",
        "Informational only; no write authorization inferred",
        identity.unlocked.clone(),
        lock_status,
        "Fastboot lock state is not proof of Motorola authorization or package acceptance.",
    );

    let has_mismatch = checks
        .iter()
        .any(|check| check.status == CheckStatus::Mismatch);
    let disposition = if has_mismatch {
        PreflightDisposition::Mismatch
    } else {
        // Even a product/Scatter match cannot prove the exact hardware SKU in bootloader mode.
        PreflightDisposition::Incomplete
    };

    FirmwarePreflightReport {
        disposition,
        checks,
        write_operations_enabled: false,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        evaluate_fastboot_firmware_preflight, evaluate_firmware_preflight, CheckStatus,
        PreflightDisposition,
    };
    use crate::firmware::{FirmwareEntry, FirmwareInspection, ScatterArchiveReport};
    use crate::scatter::{ScatterManifest, ScatterPartition};
    use crate::{DeviceIdentity, FastbootIdentity, PropertyObservation};

    fn identity() -> DeviceIdentity {
        DeviceIdentity {
            properties: vec![
                PropertyObservation {
                    property: "ro.product.manufacturer",
                    value: "motorola".to_owned(),
                },
                PropertyObservation {
                    property: "ro.product.device",
                    value: "blackjack".to_owned(),
                },
                PropertyObservation {
                    property: "ro.boot.hardware.sku",
                    value: "XT2055-2".to_owned(),
                },
                PropertyObservation {
                    property: "ro.boot.product.hardware.sku",
                    value: "dsds".to_owned(),
                },
                PropertyObservation {
                    property: "ro.board.platform",
                    value: "mt6765".to_owned(),
                },
                PropertyObservation {
                    property: "ro.boot.flash.locked",
                    value: "1".to_owned(),
                },
                PropertyObservation {
                    property: "ro.boot.vbmeta.device_state",
                    value: "locked".to_owned(),
                },
            ],
        }
    }

    fn firmware() -> FirmwareInspection {
        FirmwareInspection {
            archive_size: 100,
            sha256: "fixture".to_owned(),
            entries: vec![FirmwareEntry {
                name: "signature_frp".to_owned(),
                compressed_size: 256,
                uncompressed_size: 256,
                crc32: 0,
                is_directory: false,
            }],
            total_uncompressed_size: 100,
            case_insensitive_collisions: Vec::new(),
            flashfile: None,
            scatter: Some(ScatterArchiveReport {
                manifest: ScatterManifest {
                    platform: Some("MT6765".to_owned()),
                    project: Some("blackjack_64".to_owned()),
                    storage: Some("EMMC".to_owned()),
                    partitions: vec![ScatterPartition {
                        index: "SYS0".to_owned(),
                        name: "boot_a".to_owned(),
                        file_name: Some("boot.img".to_owned()),
                        download: true,
                        partition_type: Some("NORMAL_ROM".to_owned()),
                        partition_size: Some(0x2000000),
                        physical_start_addr: Some(0x1c100000),
                    }],
                },
                present_files: vec!["boot.img".to_owned()],
                missing_files: Vec::new(),
                partition_files: Vec::new(),
            }),
        }
    }

    #[test]
    fn fastboot_product_match_remains_incomplete_without_hardware_sku() {
        let identity = FastbootIdentity {
            product: Some("blackjack_64".to_owned()),
            unlocked: Some("no".to_owned()),
        };
        let report = evaluate_fastboot_firmware_preflight(&identity, &firmware());

        assert_eq!(report.disposition, PreflightDisposition::Incomplete);
        assert!(!report.write_operations_enabled);
        assert!(report.checks.iter().any(|check| {
            check.name == "Fastboot product" && check.status == CheckStatus::Match
        }));
    }

    #[test]
    fn fastboot_product_mismatch_fails_closed() {
        let identity = FastbootIdentity {
            product: Some("another_board".to_owned()),
            unlocked: Some("no".to_owned()),
        };
        let report = evaluate_fastboot_firmware_preflight(&identity, &firmware());

        assert_eq!(report.disposition, PreflightDisposition::Mismatch);
        assert!(!report.write_operations_enabled);
    }

    #[test]
    fn matching_metadata_never_enables_writes() {
        let report = evaluate_firmware_preflight(&identity(), &firmware());

        assert_eq!(report.disposition, PreflightDisposition::MetadataConsistent);
        assert!(!report.write_operations_enabled);
        assert!(report.checks.iter().any(|check| {
            check.name == "signature_frp artifact" && check.status == CheckStatus::Information
        }));
    }

    #[test]
    fn mismatched_hardware_sku_fails_closed() {
        let mut device = identity();
        device
            .properties
            .iter_mut()
            .find(|property| property.property == "ro.boot.hardware.sku")
            .expect("hardware SKU")
            .value = "XT2055-1".to_owned();

        let report = evaluate_firmware_preflight(&device, &firmware());
        assert_eq!(report.disposition, PreflightDisposition::Mismatch);
        assert!(!report.write_operations_enabled);
        assert!(report.checks.iter().any(|check| {
            check.name == "Hardware SKU"
                && check.status == CheckStatus::Mismatch
                && check.observed.as_deref() == Some("XT2055-1")
        }));
    }

    #[test]
    fn dual_sim_property_is_not_used_as_hardware_sku() {
        let mut device = identity();
        device
            .properties
            .retain(|property| property.property != "ro.boot.hardware.sku");
        let report = evaluate_firmware_preflight(&device, &firmware());

        assert_eq!(report.disposition, PreflightDisposition::Incomplete);
        assert!(!report.write_operations_enabled);
        assert!(report
            .checks
            .iter()
            .any(|check| { check.name == "Hardware SKU" && check.status == CheckStatus::Unknown }));
    }

    #[test]
    fn mismatched_device_codename_fails_closed() {
        let mut device = identity();
        device
            .properties
            .iter_mut()
            .find(|property| property.property == "ro.product.device")
            .expect("device codename")
            .value = "other".to_owned();

        let report = evaluate_firmware_preflight(&device, &firmware());
        assert_eq!(report.disposition, PreflightDisposition::Mismatch);
        assert!(!report.write_operations_enabled);
    }

    #[test]
    fn missing_identity_is_incomplete_not_compatible() {
        let device = DeviceIdentity {
            properties: Vec::new(),
        };
        let report = evaluate_firmware_preflight(&device, &firmware());

        assert_eq!(report.disposition, PreflightDisposition::Incomplete);
        assert!(!report.write_operations_enabled);
    }

    #[test]
    fn duplicate_identity_property_is_ambiguous_and_fails_closed() {
        let mut device = identity();
        device.properties.push(PropertyObservation {
            property: "ro.boot.hardware.sku",
            value: "XT2055-1".to_owned(),
        });

        let report = evaluate_firmware_preflight(&device, &firmware());
        assert_eq!(report.disposition, PreflightDisposition::Incomplete);
        assert!(!report.write_operations_enabled);
        assert!(report.checks.iter().any(|check| {
            check.name == "Hardware SKU"
                && check.status == CheckStatus::Unknown
                && check.observed.is_none()
        }));
    }

    #[test]
    fn duplicate_matching_identity_property_is_still_ambiguous() {
        let mut device = identity();
        device.properties.push(PropertyObservation {
            property: "ro.product.device",
            value: "blackjack".to_owned(),
        });

        let report = evaluate_firmware_preflight(&device, &firmware());
        assert_eq!(report.disposition, PreflightDisposition::Incomplete);
        assert!(!report.write_operations_enabled);
        assert!(report.checks.iter().any(|check| {
            check.name == "Device codename" && check.status == CheckStatus::Unknown
        }));
    }

    #[test]
    fn missing_scatter_images_are_reported_as_mismatch() {
        let mut package = firmware();
        package
            .scatter
            .as_mut()
            .expect("scatter")
            .missing_files
            .push("system.img".to_owned());

        let report = evaluate_firmware_preflight(&identity(), &package);
        assert_eq!(report.disposition, PreflightDisposition::Mismatch);
        assert!(!report.write_operations_enabled);
    }
}
