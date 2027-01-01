//! Read-only inspection of Android Sparse images inside a firmware ZIP.
//!
//! Entries are streamed and discarded; no image is extracted or expanded to disk.

use std::env;
use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::Path;
use xt2055_diagnostics::sparse::inspect_sparse;
use zip::ZipArchive;

const IMAGE_NAMES: &[&str] = &["userdata.img", "system.img", "system_other.img"];

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let archive_path = args.next().ok_or_else(|| {
        io::Error::new(
            ErrorKind::InvalidInput,
            "usage: sparse-inspect <firmware.zip>",
        )
    })?;
    if args.next().is_some() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            "expected exactly one firmware ZIP path",
        )
        .into());
    }

    let file = File::open(Path::new(&archive_path))?;
    let mut archive = ZipArchive::new(file)?;
    println!("Android Sparse inspection (read-only)");
    println!("Archive: {}", Path::new(&archive_path).display());

    for name in IMAGE_NAMES {
        let mut entry = archive.by_name(name).map_err(|_| {
            io::Error::new(
                ErrorKind::NotFound,
                format!("required ZIP entry not found: {name}"),
            )
        })?;
        let zip_size = entry.size();
        let compressed_size = entry.compressed_size();
        let report = inspect_sparse(&mut entry)
            .map_err(|error| io::Error::other(format!("{name}: {error:?}")))?;

        println!();
        println!("{name}");
        println!("  ZIP expanded size: {zip_size} bytes");
        println!("  ZIP compressed size: {compressed_size} bytes");
        println!(
            "  Sparse version: {}.{}",
            report.major_version, report.minor_version
        );
        println!("  Block size: {} bytes", report.block_size);
        println!("  Logical size: {} bytes", report.logical_size);
        println!("  Chunks: {}", report.total_chunks);
        println!(
            "  RAW: {} chunks, {} blocks, {} bytes",
            report.raw_chunks, report.raw_blocks, report.raw_payload_bytes
        );
        println!(
            "  FILL: {} chunks, {} blocks",
            report.fill_chunks, report.fill_blocks
        );
        println!(
            "  DONT_CARE: {} chunks, {} blocks",
            report.dont_care_chunks, report.dont_care_blocks
        );
        println!(
            "  CRC32 chunks validated: {}/{}",
            report.crc32_chunks_validated, report.crc32_chunks
        );
        println!("  image_checksum field: {:#010x}", report.image_checksum);
        let checksum_status = match report.image_checksum_status {
            "valid" => "validado",
            "not_provided" => "não fornecido (zero)",
            _ => "não verificado",
        };
        println!("  Global image checksum: {checksum_status}");
        println!("  Structural assessment: OK");
    }

    println!();
    println!("No archive entries were extracted or executed.");
    println!("No device command or write operation was performed.");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("sparse inspection failed: {error}");
        std::process::exit(2);
    }
}
