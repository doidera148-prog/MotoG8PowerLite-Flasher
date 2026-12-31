//! Read-only command-line firmware ZIP inventory.
//!
//! This binary reports archive metadata and Scatter references. Its optional payload
//! verification streams ZIP entries to EOF without extracting or writing them. It never
//! invokes ADB/Fastboot, executes package scripts, or writes to a device.

use std::env;
use std::io::{self, ErrorKind};
use std::path::Path;

use xt2055_diagnostics::firmware::{inspect_zip_package, verify_zip_payload};

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let first = args.next().ok_or_else(|| {
        io::Error::new(
            ErrorKind::InvalidInput,
            "usage: firmware-inspect [--verify-payload] <firmware.zip>",
        )
    })?;
    let verify_payload = first == "--verify-payload";
    let archive_path = if verify_payload {
        args.next().ok_or_else(|| {
            io::Error::new(
                ErrorKind::InvalidInput,
                "missing firmware ZIP path after --verify-payload",
            )
        })?
    } else {
        first
    };
    if args.next().is_some() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "expected [--verify-payload] and exactly one firmware ZIP path",
        )
        .into());
    }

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

    if let Some(scatter) = report.scatter {
        let manifest = scatter.manifest;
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

    if let Some(flashfile) = report.flashfile {
        println!();
        println!("flashfile.xml metadata (untrusted package data)");
        println!("References found: {}", flashfile.present_files.len());
        println!("References missing: {}", flashfile.missing_files.len());
    }

    println!();
    println!("No archive entries were extracted or executed.");
    println!("No device was contacted or modified.");
    println!("The signature artifact is only inventoried; it is never sent to a device.");
    println!(
        "This report does not verify Motorola authenticity, authorization, or flash compatibility."
    );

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

    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}
