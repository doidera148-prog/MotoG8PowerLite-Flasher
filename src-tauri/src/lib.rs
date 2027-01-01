use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{fs, io::Read, path::{Path, PathBuf}, process::Command};
use tauri::Manager;

#[derive(Serialize)]
struct UsbDevice {
    bus_path: String,
    vendor_id: String,
    product_id: String,
    manufacturer: Option<String>,
    product: Option<String>,
}

#[derive(Serialize)]
struct Doctor {
    python_available: bool,
    adapter_exit_code: Option<i32>,
    adapter_json: Option<serde_json::Value>,
    output: String,
}

#[derive(Serialize)]
struct FirmwareInfo {
    path: String,
    size_bytes: u64,
    sha256: String,
    extension: String,
    warning: String,
}

fn first_existing(paths: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    paths.into_iter().find(|path| path.is_file())
}

fn bundled_adapter(resource_dir: &Path) -> Option<PathBuf> {
    first_existing([
        resource_dir.join("app/adapter/mtkclient_adapter.py"),
        resource_dir.join("mtkclient_adapter.py"),
    ])
}

fn bundled_python(resource_dir: &Path) -> Option<PathBuf> {
    first_existing([
        resource_dir.join("runtime/bin/python"),
        resource_dir.join("runtime/bin/python3"),
    ])
}

#[tauri::command]
fn list_usb_devices() -> Result<Vec<UsbDevice>, String> {
    let root = Path::new("/sys/bus/usb/devices");
    let entries = fs::read_dir(root).map_err(|e| format!("Não foi possível ler USB sysfs: {e}"))?;
    let mut devices = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let vendor = match fs::read_to_string(path.join("idVendor")) { Ok(v) => v.trim().to_ascii_lowercase(), Err(_) => continue };
        let product = match fs::read_to_string(path.join("idProduct")) { Ok(v) => v.trim().to_ascii_lowercase(), Err(_) => continue };
        let read_optional = |name: &str| fs::read_to_string(path.join(name)).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        devices.push(UsbDevice {
            bus_path: entry.file_name().to_string_lossy().into_owned(),
            vendor_id: vendor,
            product_id: product,
            manufacturer: read_optional("manufacturer"),
            product: read_optional("product"),
        });
    }
    devices.sort_by(|a,b| a.bus_path.cmp(&b.bus_path));
    Ok(devices)
}

#[tauri::command]
fn run_doctor(app: tauri::AppHandle) -> Doctor {
    let resource_dir = app.path().resource_dir().ok();
    let bundled = resource_dir.as_deref().and_then(|dir| {
        bundled_adapter(dir).map(|adapter| {
            let python = bundled_python(dir).unwrap_or_else(|| PathBuf::from("python3"));
            (python, adapter)
        })
    });

    let result = if let Some((python, adapter)) = bundled {
        Command::new(python).arg(adapter).arg("doctor").output()
    } else {
        // Resolve the source-tree adapter independently of the process working
        // directory; the latter is not stable for installed desktop apps.
        let source_adapter = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../app/adapter/mtkclient_adapter.py");
        if source_adapter.is_file() {
            Command::new("python3").arg(source_adapter).arg("doctor").output()
        } else {
            return Doctor {
                python_available: false,
                adapter_exit_code: None,
                adapter_json: None,
                output: format!(
                    "Adaptador MTKClient não encontrado. Diretório de recursos: {}",
                    resource_dir.map_or_else(|| "indisponível".to_string(), |p| p.display().to_string())
                ),
            };
        }
    };

    match result {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).to_string();
            let output = if stderr.is_empty() { stdout } else if stdout.is_empty() {
                stderr
            } else {
                format!("{stdout}\n{stderr}")
            };
            Doctor {
                python_available: true,
                adapter_exit_code: out.status.code(),
                adapter_json: serde_json::from_slice(&out.stdout).ok(),
                output,
            }
        }
        Err(e) => Doctor { python_available: false, adapter_exit_code: None, adapter_json: None, output: e.to_string() },
    }
}

#[tauri::command]
fn inspect_firmware(path: String) -> Result<FirmwareInfo, String> {
    let p = Path::new(&path);
    if !p.is_file() { return Err("O caminho não aponta para um arquivo regular.".into()); }
    let metadata = fs::metadata(p).map_err(|e| e.to_string())?;
    let mut file = fs::File::open(p).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 { break; }
        hasher.update(&buffer[..read]);
    }
    let hash = hex::encode(hasher.finalize());
    let extension = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    let warning = if ["zip", "bin", "img", "xml", "txt", "scatter"].contains(&extension.as_str()) {
        "Arquivo identificado pela extensão. Ainda é necessário validar pacote, modelo, partições e origem antes de qualquer gravação.".to_string()
    } else {
        "Formato não reconhecido como pacote de firmware comum. Nenhuma gravação foi iniciada.".to_string()
    };
    Ok(FirmwareInfo { path, size_bytes: metadata.len(), sha256: hash, extension, warning })
}

#[tauri::command]
fn app_info() -> serde_json::Value {
    serde_json::json!({
        "name": "Moto G8 Power Lite Flasher",
        "version": env!("CARGO_PKG_VERSION"),
        "target": "Linux .deb",
        "device": "Motorola Moto G8 Power Lite XT2055-2 / MT6765",
        "write_operations_enabled": false
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![list_usb_devices, run_doctor, inspect_firmware, app_info])
        .run(tauri::generate_context!())
        .expect("erro ao executar Moto G8 Power Lite Flasher");
}

#[cfg(test)]
mod tests {
    use super::{bundled_adapter, bundled_python};
    use std::{fs, path::Path};

    #[test]
    fn finds_adapter_in_tauri_resource_subdirectory() {
        let root = std::env::temp_dir().join(format!("moto-flasher-test-{}", std::process::id()));
        let adapter = root.join("app/adapter/mtkclient_adapter.py");
        fs::create_dir_all(adapter.parent().unwrap()).unwrap();
        fs::write(&adapter, "# test").unwrap();
        assert_eq!(bundled_adapter(Path::new(&root)), Some(adapter));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn finds_bundled_python_runtime() {
        let root = std::env::temp_dir().join(format!("moto-flasher-python-test-{}", std::process::id()));
        let python = root.join("runtime/bin/python");
        fs::create_dir_all(python.parent().unwrap()).unwrap();
        fs::write(&python, "#!/bin/sh").unwrap();
        assert_eq!(bundled_python(Path::new(&root)), Some(python));
        fs::remove_dir_all(root).unwrap();
    }
}
