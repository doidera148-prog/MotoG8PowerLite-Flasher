use serde::Serialize;
use std::path::PathBuf;
use xt2055_diagnostics::firmware::inspect_zip_package;
use xt2055_diagnostics::{discover_devices as discover, AdbState};

#[derive(Serialize)]
struct DeviceSummary {
    adb_devices: Vec<String>,
    fastboot_devices: usize,
    adb_error: Option<String>,
    fastboot_error: Option<String>,
}

#[derive(Serialize)]
struct FirmwareSummary {
    archive_size: u64,
    sha256: String,
    entries: usize,
    expanded_size: u64,
    scatter_platform: Option<String>,
    scatter_project: Option<String>,
    scatter_storage: Option<String>,
    scatter_partitions: usize,
    downloadable_images_present: usize,
    downloadable_images_missing: usize,
    authenticity: &'static str,
    write_operations_enabled: bool,
}

#[tauri::command]
async fn discover_devices() -> DeviceSummary {
    let report = tauri::async_runtime::spawn_blocking(discover).await;
    let report = match report {
        Ok(report) => report,
        Err(_) => {
            return DeviceSummary {
                adb_devices: Vec::new(),
                fastboot_devices: 0,
                adb_error: Some("Falha interna durante a descoberta ADB.".to_owned()),
                fastboot_error: Some("Falha interna durante a descoberta Fastboot.".to_owned()),
            };
        }
    };

    let (adb_devices, adb_error) = match report.adb {
        Ok(devices) => (
            devices
                .into_iter()
                .map(|device| match device.adb_state {
                    Some(AdbState::Device) => "Android conectado (ADB autorizado)".to_owned(),
                    Some(AdbState::Unauthorized) => "Android detectado (depuração não autorizada)".to_owned(),
                    Some(AdbState::Offline) => "Android detectado (offline)".to_owned(),
                    Some(AdbState::Recovery) => "Android em Recovery".to_owned(),
                    Some(AdbState::Sideload) => "Android em Sideload".to_owned(),
                    Some(AdbState::Bootloader) => "Android em Bootloader via ADB".to_owned(),
                    Some(AdbState::Unknown(_)) => "Dispositivo ADB em estado não reconhecido".to_owned(),
                    None => "Dispositivo ADB em estado desconhecido".to_owned(),
                })
                .collect(),
            None,
        ),
        Err(_) => (Vec::new(), Some("Falha na consulta ADB. Verifique a instalação do platform-tools.".to_owned())),
    };
    let (fastboot_devices, fastboot_error) = match report.fastboot {
        Ok(devices) => (devices.len(), None),
        Err(_) => (0, Some("Falha na consulta Fastboot. Verifique a instalação do platform-tools.".to_owned())),
    };

    DeviceSummary {
        adb_devices,
        fastboot_devices,
        adb_error,
        fastboot_error,
    }
}

#[tauri::command]
async fn inspect_firmware(path: String) -> Result<FirmwareSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let firmware_path = PathBuf::from(path);
        if !firmware_path.is_file() {
            return Err("O caminho informado não é um arquivo regular.".to_owned());
        }

        let report = inspect_zip_package(&firmware_path)
            .map_err(|_| "Não foi possível inspecionar o ZIP. Verifique se o arquivo é válido e legível.".to_owned())?;
        let (
            scatter_platform,
            scatter_project,
            scatter_storage,
            scatter_partitions,
            downloadable_images_present,
            downloadable_images_missing,
        ) = match report.scatter.as_ref() {
            Some(scatter) => (
                scatter.manifest.platform.clone(),
                scatter.manifest.project.clone(),
                scatter.manifest.storage.clone(),
                scatter.manifest.partitions.len(),
                scatter.present_files.len(),
                scatter.missing_files.len(),
            ),
            None => (None, None, None, 0, 0, 0),
        };

        Ok(FirmwareSummary {
            archive_size: report.archive_size,
            sha256: report.sha256,
            entries: report.entries.len(),
            expanded_size: report.total_uncompressed_size,
            scatter_platform,
            scatter_project,
            scatter_storage,
            scatter_partitions,
            downloadable_images_present,
            downloadable_images_missing,
            authenticity: "Não verificada — inventário não autentica firmware",
            write_operations_enabled: false,
        })
    })
    .await
    .map_err(|_| "Falha interna durante a inspeção do firmware.".to_owned())?
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![discover_devices, inspect_firmware])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o aplicativo Tauri");
}
