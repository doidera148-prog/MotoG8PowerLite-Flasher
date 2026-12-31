//! Read-only command-line firmware ZIP inventory.
//!
//! This binary reports archive metadata and Scatter references. It never invokes
//! ADB/Fastboot, executes package scripts, extracts entries, or writes to a device.

use std::env;
use std::io::{self, ErrorKind};
use std::path::Path;

use xt2055_diagnostics::firmware::inspect_zip_package;

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let archive_path = args.next().ok_or_else(|| {
        io::Error::new(
            ErrorKind::InvalidInput,
            "usage: firmware-inspect <firmware.zip>",
        )
    })?;
    if args.next().is_some() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "expected exactly one firmware ZIP path",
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

    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}
