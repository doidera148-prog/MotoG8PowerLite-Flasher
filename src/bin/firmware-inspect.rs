//! Read-only command-line firmware inventory and optional device preflight.
//!
//! Package payload verification streams ZIP entries without extracting them.
//! Device preflight uses only ADB discovery and allowlisted getprop queries.
//! No package script is executed and no device write operation is available.

use std::env;
use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::Path;

use xt2055_diagnostics::firmware::{inspect_zip_package, verify_zip_payload};
use xt2055_diagnostics::preflight::evaluate_firmware_preflight;
use xt2055_diagnostics::{discover_adb_devices, read_device_identity, select_adb_device};

fn parse_args() -> Result<(bool, bool, OsString), io::Error> {
    let mut verify_payload = false;
    let mut preflight = false;
    let mut archive_path = None;

    for argument in env::args_os().skip(1) {
        if argument == "--verify-payload" {
            if verify_payload {
                return Err(io::Error::new(
                    ErrorKind::InvalidInput,
                    "duplicate --verify-payload option",
                ));
            }
            verify_payload = true;
        } else if argument == "--preflight" {
            if preflight {
                return Err(io::Error::new(
                    ErrorKind::InvalidInput,
                    "duplicate --preflight option",
                ));
            }
            preflight = true;
        } else if argument.to_string_lossy().starts_with("--") {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "unknown option; usage: firmware-inspect [--verify-payload] [--preflight] <firmware.zip>",
            ));
        } else if archive_path.replace(argument).is_some() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "expected exactly one firmware ZIP path",
            ));
        }
    }

    let archive_path = archive_path.ok_or_else(|| {
        io::Error::new(
            ErrorKind::InvalidInput,
            "usage: firmware-inspect [--verify-payload] [--preflight] <firmware.zip>",
        )
    })?;

    Ok((verify_payload, preflight, archive_path))
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let (verify_payload, preflight, archive_path) = parse_args()?;
    let path = Path::new(&archive_path);
    let report = inspect_zip_package(path)
        .map_err(|error| io::Error::other(format!("firmware inspection failed: {error:?}")))?;

    println!("Firmware archive inventory (read-only)");
    println!("File: {}", path.display());
    println!("Size: {} bytes", report.archive_size);
    println!("SHA-256: {}", report.sha256);
    println!("ZIP entries: {}", report.entries.len());
    println!(
        "Declared expanded size: {} bytes",
        report.total_uncompressed_size
    );
    println!("Payload CRC verification: not performed");

    match report
        .entries
        .iter()
        .find(|entry| !entry.is_directory && entry.name == "signature_frp")
    {
        Some(entry) if entry.uncompressed_size == 256 => {
            println!("Motorola Fastboot signature artifact: present (256 bytes)");
        }
        Some(entry) => {
            println!(
                "Motorola Fastboot signature artifact: present, unexpected size ({} bytes; expected 256)",
                entry.uncompressed_size
            );
        }
        None => println!("Motorola Fastboot signature artifact: not found"),
    }

    if let Some(scatter) = report.scatter.as_ref() {
        let manifest = &scatter.manifest;
        println!();
        println!("MediaTek Scatter metadata (untrusted package data)");
        println!(
            "Platform: {}",
            manifest.platform.as_deref().unwrap_or("not declared")
        );
        println!(
            "Project: {}",
            manifest.project.as_deref().unwrap_or("not declared")
        );
        println!(
            "Storage: {}",
            manifest.storage.as_deref().unwrap_or("not declared")
        );
        println!("Partitions: {}", manifest.partitions.len());

        let downloadable = manifest
            .partitions
            .iter()
            .filter(|partition| partition.download)
            .count();
        println!("Entries marked is_download=true: {downloadable}");
        println!("Image references found: {}", scatter.present_files.len());
        println!("Image references missing: {}", scatter.missing_files.len());

        println!();
        println!("Scatter partition layout (untrusted metadata; not device measurements):");
        for partition in &manifest.partitions {
            let size = partition
                .partition_size
                .map(|value| format!("0x{value:x} ({value} bytes)"))
                .unwrap_or_else(|| "not declared".to_owned());
            let start = partition
                .physical_start_addr
                .map(|value| format!("0x{value:x}"))
                .unwrap_or_else(|| "not declared".to_owned());
            println!(
                "  {:16} size={:>24} physical_start={}",
                partition.name, size, start
            );
        }

        println!();
        println!("Downloadable image references (not flash instructions):");
        for partition in manifest
            .partitions
            .iter()
            .filter(|partition| partition.download)
        {
            if let Some(file_name) = partition.file_name.as_deref() {
                let present = scatter.present_files.iter().any(|name| name == file_name);
                println!(
                    "  {} -> {} [{}]",
                    partition.name,
                    file_name,
                    if present { "present" } else { "MISSING" }
                );
            }
        }
    } else {
        println!();
        println!("MediaTek Scatter: not found");
    }

    if let Some(flashfile) = report.flashfile.as_ref() {
        println!();
        println!("flashfile.xml metadata (untrusted package data)");
        println!("References found: {}", flashfile.present_files.len());
        println!("References missing: {}", flashfile.missing_files.len());
    }

    if verify_payload {
        println!();
        println!("Streaming ZIP payload integrity verification (read-only)");
        println!("This may take several minutes and perform substantial disk I/O.");
        let verification = verify_zip_payload(path).map_err(|error| {
            io::Error::other(format!("firmware payload verification failed: {error:?}"))
        })?;
        println!(
            "Payload entries verified: {}",
            verification.verified_entries
        );
        println!(
            "Expanded payload bytes verified: {}",
            verification.verified_uncompressed_bytes
        );
        println!("ZIP CRC-32 and declared expanded sizes matched.");
        println!("This does not verify Motorola authenticity or device compatibility.");
    }

    if preflight {
        println!();
        println!("Device/firmware preflight (read-only)");
        let devices = discover_adb_devices()
            .map_err(|error| io::Error::other(format!("ADB discovery failed: {error:?}")))?;
        if devices.len() != 1 {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                format!(
                    "preflight requires exactly one ADB-visible device; found {}",
                    devices.len()
                ),
            )
            .into());
        }
        let selected = select_adb_device(&devices[0]).map_err(|error| {
            io::Error::other(format!(
                "ADB device is not eligible for identity reading: {error:?}"
            ))
        })?;
        let identity = read_device_identity(&selected)
            .map_err(|error| io::Error::other(format!("device identity read failed: {error:?}")))?;
        let assessment = evaluate_firmware_preflight(&identity, &report);

        println!("Metadata assessment: {:?}", assessment.disposition);
        for check in &assessment.checks {
            println!("[{:?}] {}", check.status, check.name);
            println!("  Expected: {}", check.expected);
            println!(
                "  Observed: {}",
                check.observed.as_deref().unwrap_or("not available")
            );
            println!("  Detail: {}", check.detail);
        }
        println!(
            "Write operations enabled: {}",
            assessment.write_operations_enabled
        );
        println!(
            "A metadata match does not establish Motorola authenticity, authorization, or flash safety."
        );
    }

    println!();
    println!("No archive entries were extracted or executed.");
    println!("No device write operation was performed.");
    println!("The signature artifact is never sent to a device.");

    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}
