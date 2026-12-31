use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set by Cargo"),
    );
    let icon_dir = manifest_dir.join("icons");
    let icon_path = icon_dir.join("icon.png");

    if !icon_path.exists() {
        fs::create_dir_all(&icon_dir).expect("create Tauri icon directory");
        // Valid 32x32 RGBA PNG placeholder for development builds.
        // Replace with the final branded icon before packaging releases.
        const ICON_PNG: &[u8] = &[
            0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d,
            0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00, 0x20,
            0x08, 0x06, 0x00, 0x00, 0x00, 0x73, 0x7a, 0x7a, 0xf4, 0x00, 0x00, 0x00,
            0x2f, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0xed, 0xce, 0x21, 0x01, 0x00,
            0x00, 0x08, 0x03, 0x30, 0x7a, 0xd1, 0x96, 0x76, 0xa4, 0x80, 0x18, 0x37,
            0x13, 0xf3, 0xab, 0x9d, 0xbe, 0xa4, 0x12, 0x10, 0x10, 0x10, 0x10, 0x10,
            0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x48, 0x07,
            0x1e, 0xd6, 0x2a, 0x14, 0xa6, 0xf9, 0x22, 0x41, 0x61, 0x00, 0x00, 0x00,
            0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
        ];
        fs::write(&icon_path, ICON_PNG).expect("write placeholder Tauri icon");
    }

    let ico_path = icon_dir.join("icon.ico");
    if !ico_path.exists() {
        // Windows resource generation requires an ICO. PNG payloads inside ICO
        // containers are supported by modern Windows versions.
        let png = fs::read(&icon_path).expect("read Tauri PNG icon");
        let image_size = u32::try_from(png.len()).expect("PNG icon fits in ICO size field");
        let mut ico = Vec::with_capacity(22 + png.len());
        ico.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
        ico.extend_from_slice(&[32, 32, 0, 0]);
        ico.extend_from_slice(&1_u16.to_le_bytes());
        ico.extend_from_slice(&32_u16.to_le_bytes());
        ico.extend_from_slice(&image_size.to_le_bytes());
        ico.extend_from_slice(&22_u32.to_le_bytes());
        ico.extend_from_slice(&png);
        fs::write(&ico_path, ico).expect("write placeholder Windows ICO icon");
    }

    println!("cargo:rerun-if-changed=build.rs");

    tauri_build::build();
}
