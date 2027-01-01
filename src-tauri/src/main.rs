use serde::Serialize;
use std::io::Read;
use std::path::PathBuf;
use xt2055_diagnostics::da_container::inspect_da_container_bytes;
use xt2055_diagnostics::artifact::{inspect_artifact, ArtifactMarkerOffset};
use xt2055_diagnostics::firmware::{
    inspect_xt2055_sparse_entries, inspect_zip_package, verify_zip_payload,
    FirmwareInspectionError,
};
use xt2055_diagnostics::sparse::SparseParseError;
use xt2055_diagnostics::mediatek_preloader::identify_preloader_devices;
use xt2055_diagnostics::mediatek_usb::{
    discover_mediatek_usb_devices, interface_has_bulk_in_out_pair,
    observe_mediatek_usb_window as observe_usb_window, MediaTekUsbObservationState,
    MediaTekUsbEndpoint, MediaTekUsbSessionState, MediaTekUsbStage,
};
use xt2055_diagnostics::preflight::{evaluate_fastboot_firmware_preflight, evaluate_firmware_preflight, CheckStatus, PreflightDisposition};
use xt2055_diagnostics::{
    discover_adb_devices, discover_devices as discover, discover_fastboot_devices, read_device_identity,
    read_fastboot_identity, select_adb_device, select_fastboot_device, AdbState,
};

#[derive(Serialize)]
struct ArtifactMarkerOffsetSummary {
    marker: &'static str,
    offset: u64,
}

#[derive(Serialize)]
struct ArtifactSummary {
    file_size: u64,
    sha256: String,
    digest_scope: &'static str,
    provenance_status: &'static str,
    header_hex: String,
    detected_format: &'static str,
    classification: &'static str,
    artifact_kind: &'static str,
    platform_markers: Vec<&'static str>,
    marker_offsets: Vec<ArtifactMarkerOffsetSummary>,
    compatibility: &'static str,
    structural_validation: &'static str,
    hwcode_verified: bool,
    device_compatibility_verified: bool,
    service_authorization_verified: bool,
    artifact_executed: bool,
}

#[derive(Serialize)]
struct DaSectionSummary {
    file_offset: u32,
    file_size: u32,
    load_address: u32,
    signature_size: u32,
}

#[derive(Serialize)]
struct DaEntrySummary {
    entry_offset: usize,
    hw_code: u16,
    hw_sub_code: u16,
    section_count: u16,
    sections: Vec<DaSectionSummary>,
}

#[derive(Serialize)]
struct DaContainerSummary {
    file_size: usize,
    matched_hw_codes: Vec<u16>,
    entries: Vec<DaEntrySummary>,
    signature_validation: &'static str,
    device_compatibility: &'static str,
    artifact_executed: bool,
}

#[derive(Serialize)]
struct DeviceSummary {
    adb_devices: Vec<String>,
    fastboot_devices: usize,
    fastboot_product: Option<String>,
    fastboot_unlocked: Option<String>,
    adb_error: Option<String>,
    fastboot_error: Option<String>,
    fastboot_identity_error: Option<String>,
}

#[derive(Serialize)]
struct MediaTekUsbEndpointSummary {
    address: u8,
    attributes: u8,
    transfer_type: &'static str,
    direction: &'static str,
    max_packet_size: u16,
    interval: u8,
}

#[derive(Serialize)]
struct MediaTekUsbInterfaceSummary {
    configuration: u8,
    interface_number: u8,
    alternate_setting: u8,
    class_code: u8,
    subclass_code: u8,
    protocol_code: u8,
    has_bulk_in_out_pair: bool,
    endpoints: Vec<MediaTekUsbEndpointSummary>,
}

#[derive(Serialize)]
struct MediaTekUsbDeviceSummary {
    vendor_id: String,
    product_id: String,
    stage: &'static str,
    session_state: &'static str,
    interfaces: Vec<MediaTekUsbInterfaceSummary>,
    descriptor_warnings: Vec<String>,
}

#[derive(Serialize)]
struct MediaTekUsbDiscoverySummary {
    state: &'static str,
    devices: Vec<MediaTekUsbDeviceSummary>,
    warnings: Vec<String>,
}


#[derive(Serialize)]
struct MediaTekUsbTimelineEventSummary {
    elapsed_ms: u64,
    connected: Vec<String>,
    disconnected: Vec<String>,
    present: Vec<String>,
}

#[derive(Serialize)]
struct MediaTekUsbTimelineSummary {
    elapsed_ms: u64,
    samples: usize,
    brom_candidate_samples: usize,
    preloader_samples: usize,
    inconclusive_samples: usize,
    brom_first_seen_ms: Option<u64>,
    brom_last_seen_ms: Option<u64>,
    brom_observed_span_ms: Option<u64>,
    brom_disconnect_events: usize,
    preloader_after_brom_ms: Option<u64>,
    sequence_classification: &'static str,
    sequence_note: &'static str,
    events: Vec<MediaTekUsbTimelineEventSummary>,
}

#[derive(Serialize)]
struct ScatterFileReferenceSummary {
    partition_name: String,
    file_name: String,
    present: bool,
    referenced_by_partitions: usize,
}

#[derive(Serialize)]
struct FlashfileReferenceSummary {
    element: String,
    operation: Option<String>,
    partition: Option<String>,
    file: Option<String>,
    file_present: Option<bool>,
}

#[derive(Serialize)]
struct FirmwareSummary {
    archive_size: u64,
    sha256: String,
    entries: usize,
    expanded_size: u64,
    case_insensitive_collisions: Vec<Vec<String>>,
    scatter_platform: Option<String>,
    scatter_project: Option<String>,
    scatter_storage: Option<String>,
    scatter_partitions: usize,
    downloadable_images_present: usize,
    downloadable_images_missing: usize,
    scatter_file_references: Vec<ScatterFileReferenceSummary>,
    flashfile_root: Option<String>,
    flashfile_element_count: usize,
    flashfile_operations: Vec<String>,
    flashfile_partitions: Vec<String>,
    flashfile_references: Vec<FlashfileReferenceSummary>,
    flashfile_files_present: usize,
    flashfile_files_missing: usize,
    authenticity: &'static str,
    write_operations_enabled: bool,
}


#[derive(Serialize)]
struct PreflightCheckSummary {
    name: String,
    status: &'static str,
    expected: String,
    observed: Option<String>,
    detail: String,
}

#[derive(Serialize)]
struct PreflightSummary {
    disposition: &'static str,
    checks: Vec<PreflightCheckSummary>,
    authenticity: &'static str,
    write_operations_enabled: bool,
}

#[derive(Serialize)]
struct PayloadVerificationSummary {
    verified_entries: usize,
    verified_uncompressed_bytes: u64,
    authenticity: &'static str,
}

#[derive(Serialize)]
struct SparseEntrySummary {
    name: String,
    present: bool,
    format: Option<&'static str>,
    block_size: Option<u32>,
    total_blocks: Option<u32>,
    logical_size: Option<u64>,
    raw_chunks: Option<u32>,
    raw_blocks: Option<u64>,
    fill_chunks: Option<u32>,
    fill_blocks: Option<u64>,
    dont_care_chunks: Option<u32>,
    dont_care_blocks: Option<u64>,
    crc32_chunks_validated: Option<u32>,
    image_checksum: Option<u32>,
    image_checksum_status: Option<&'static str>,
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
                fastboot_product: None,
                fastboot_unlocked: None,
                adb_error: Some("Falha interna durante a descoberta ADB.".to_owned()),
                fastboot_error: Some("Falha interna durante a descoberta Fastboot.".to_owned()),
                fastboot_identity_error: None,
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
    let (
        fastboot_devices,
        fastboot_product,
        fastboot_unlocked,
        fastboot_error,
        fastboot_identity_error,
    ) = match report.fastboot {
        Ok(devices) => {
            let count = devices.len();
            if count == 1 {
                match select_fastboot_device(&devices[0])
                    .and_then(|selected| read_fastboot_identity(&selected))
                {
                    Ok(identity) => (
                        count,
                        identity.product,
                        identity.unlocked,
                        None,
                        None,
                    ),
                    Err(_) => (
                        count,
                        None,
                        None,
                        None,
                        Some("Dispositivo detectado, mas não foi possível ler product/unlocked.".to_owned()),
                    ),
                }
            } else {
                (
                    count,
                    None,
                    None,
                    None,
                    if count > 1 {
                        Some("Mais de um dispositivo Fastboot; identidade não consultada para evitar ambiguidade.".to_owned())
                    } else {
                        None
                    },
                )
            }
        }
        Err(_) => (
            0,
            None,
            None,
            Some("Falha na consulta Fastboot. Verifique a instalação do platform-tools.".to_owned()),
            None,
        ),
    };

    DeviceSummary {
        adb_devices,
        fastboot_devices,
        fastboot_product,
        fastboot_unlocked,
        adb_error,
        fastboot_error,
        fastboot_identity_error,
    }
}

#[tauri::command]
async fn identify_mediatek_preloader() -> Result<xt2055_diagnostics::mediatek_preloader::PreloaderProbeReport, String> {
    tauri::async_runtime::spawn_blocking(identify_preloader_devices)
        .await
        .map_err(|_| "Falha interna durante a identificação Preloader.".to_owned())
}

#[tauri::command]
async fn inspect_mediatek_usb() -> Result<MediaTekUsbDiscoverySummary, String> {
    tauri::async_runtime::spawn_blocking(|| {
        discover_mediatek_usb_devices().map(|discovery| {
            let devices = discovery.devices
                .into_iter()
                .map(|device| MediaTekUsbDeviceSummary {
                    vendor_id: format!("{:04x}", device.vendor_id),
                    product_id: format!("{:04x}", device.product_id),
                    stage: match device.stage {
                        MediaTekUsbStage::BootRomCandidate => "boot_rom_candidate",
                        MediaTekUsbStage::PreloaderObserved => "preloader_pid_matched",
                        MediaTekUsbStage::PreloaderCandidate => "preloader_candidate",
                        MediaTekUsbStage::Ambiguous => "ambiguous",
                    },
                    session_state: match device.session_state {
                        MediaTekUsbSessionState::NotAttempted => "not_attempted",
                    },
                    descriptor_warnings: device.descriptor_warnings,
                    interfaces: device
                        .interfaces
                        .into_iter()
                        .map(|interface| MediaTekUsbInterfaceSummary {
                            configuration: interface.configuration,
                            interface_number: interface.interface_number,
                            alternate_setting: interface.alternate_setting,
                            class_code: interface.class_code,
                            subclass_code: interface.subclass_code,
                            protocol_code: interface.protocol_code,
                            has_bulk_in_out_pair: interface_has_bulk_in_out_pair(&interface),
                            endpoints: interface
                                .endpoints
                                .into_iter()
                                .map(|endpoint: MediaTekUsbEndpoint| MediaTekUsbEndpointSummary {
                                    address: endpoint.address,
                                    attributes: endpoint.attributes,
                                    transfer_type: match endpoint.attributes & 0x03 {
                                        0 => "control",
                                        1 => "isochronous",
                                        2 => "bulk",
                                        _ => "interrupt",
                                    },
                                    direction: if endpoint.address & 0x80 != 0 {
                                        "IN"
                                    } else {
                                        "OUT"
                                    },
                                    max_packet_size: endpoint.max_packet_size,
                                    interval: endpoint.interval,
                                })
                                .collect(),
                        })
                        .collect(),
                })
                .collect();
            MediaTekUsbDiscoverySummary {
                state: match discovery.state {
                    MediaTekUsbObservationState::NotDetected => "not_detected",
                    MediaTekUsbObservationState::DevicesObserved => "devices_observed",
                    MediaTekUsbObservationState::Inconclusive => "inconclusive",
                },
                devices,
                warnings: discovery.warnings,
            }
        })
    })
    .await
    .map_err(|_| "Falha interna durante a enumeração USB MediaTek.".to_owned())?
}


fn classify_usb_sequence(timeline: &xt2055_diagnostics::mediatek_usb::MediaTekUsbTimeline) -> &'static str {
    if timeline.brom_candidate_samples == 0 && timeline.preloader_samples > 0 {
        "preloader_without_brom_candidate"
    } else if timeline.brom_candidate_samples == 0 {
        "no_brom_candidate_observed"
    } else if timeline.preloader_after_brom_ms.is_some() {
        "brom_candidate_then_preloader"
    } else if timeline.events.iter().scan(false, |disconnected, event| {
        let reappeared = *disconnected && event.connected.contains(&(0x0e8d, 0x0003));
        if event.disconnected.contains(&(0x0e8d, 0x0003)) {
            *disconnected = true;
        }
        Some(reappeared)
    }).any(|reappeared| reappeared) {
        "brom_disconnect_then_reappeared"
    } else if timeline.brom_disconnect_events > 0 {
        "brom_candidate_then_disconnect"
    } else {
        "brom_candidate_observed_no_transition"
    }
}

fn usb_sequence_note(timeline: &xt2055_diagnostics::mediatek_usb::MediaTekUsbTimeline) -> &'static str {
    if timeline.inconclusive_samples > 0 {
        "Houve amostras inconclusivas; a sequência pode estar incompleta."
    } else if timeline.brom_candidate_samples == 0 && timeline.preloader_samples > 0 {
        "Um PID da lista pública de Preloader MediaTek foi observado, mas 0E8D:0003 (candidato BROM) não apareceu nas amostras. Isso não exclui uma janela BROM anterior ou curta demais."
    } else if timeline.brom_candidate_samples == 0 {
        "0E8D:0003 não apareceu nas amostras. Uma janela curta pode ter sido perdida entre capturas."
    } else if timeline.preloader_after_brom_ms.is_some() {
        "Foi observado VID/PID candidato a BROM e depois Preloader; isso não confirma handshake nem sessão BROM."
    } else if timeline.brom_disconnect_events > 0 {
        "O VID/PID candidato a BROM desapareceu; nenhum Preloader posterior foi observado nesta janela."
    } else {
        "O VID/PID candidato a BROM apareceu, sem transição posterior classificável nesta janela."
    }
}

#[tauri::command]
async fn observe_mediatek_usb_window(window_ms: u64) -> Result<MediaTekUsbTimelineSummary, String> {
    if !(1_000..=15_000).contains(&window_ms) {
        return Err("A janela de observação deve ficar entre 1.000 e 15.000 ms.".to_owned());
    }

    tauri::async_runtime::spawn_blocking(move || {
        let timeline = observe_usb_window(std::time::Duration::from_millis(window_ms))?;
        let format_ids = |ids: Vec<(u16, u16)>| {
            ids.into_iter()
                .map(|(vendor, product)| format!("{vendor:04X}:{product:04X}"))
                .collect()
        };
        Ok(MediaTekUsbTimelineSummary {
            elapsed_ms: timeline.elapsed_ms,
            samples: timeline.samples,
            brom_candidate_samples: timeline.brom_candidate_samples,
            preloader_samples: timeline.preloader_samples,
            inconclusive_samples: timeline.inconclusive_samples,
            brom_first_seen_ms: timeline.brom_first_seen_ms,
            brom_last_seen_ms: timeline.brom_last_seen_ms,
            brom_observed_span_ms: timeline.brom_observed_span_ms,
            brom_disconnect_events: timeline.brom_disconnect_events,
            preloader_after_brom_ms: timeline.preloader_after_brom_ms,
            sequence_classification: classify_usb_sequence(&timeline),
            sequence_note: usb_sequence_note(&timeline),
            events: timeline.events.into_iter().map(|event| {
                MediaTekUsbTimelineEventSummary {
                    elapsed_ms: event.elapsed_ms,
                    connected: format_ids(event.connected),
                    disconnected: format_ids(event.disconnected),
                    present: format_ids(event.present),
                }
            }).collect(),
        })
    })
    .await
    .map_err(|_| "Falha interna durante a observação USB temporizada.".to_owned())?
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
        let (flashfile_root, flashfile_element_count, flashfile_operations, flashfile_partitions,
            flashfile_references, flashfile_files_present, flashfile_files_missing) =
            match report.flashfile.as_ref() {
                Some(flashfile) => {
                    let available: std::collections::HashSet<&str> = report.entries.iter()
                        .filter(|entry| !entry.is_directory)
                        .map(|entry| entry.name.as_str()).collect();
                    let references = flashfile.manifest.references.iter().map(|reference| {
                        FlashfileReferenceSummary {
                            element: reference.element.clone(),
                            operation: reference.operation.clone(),
                            partition: reference.partition.clone(),
                            file: reference.file.clone(),
                            file_present: reference.file.as_ref().map(|name| available.contains(name.as_str())),
                        }
                    }).collect();
                    (flashfile.manifest.root_element.clone(), flashfile.manifest.element_count,
                     flashfile.manifest.operations.clone(), flashfile.manifest.partitions.clone(),
                     references, flashfile.present_files.len(), flashfile.missing_files.len())
                }
                None => (None, 0, Vec::new(), Vec::new(), Vec::new(), 0, 0),
            };

        let (
            scatter_platform,
            scatter_project,
            scatter_storage,
            scatter_partitions,
            downloadable_images_present,
            downloadable_images_missing,
            scatter_file_references,
        ) = match report.scatter.as_ref() {
            Some(scatter) => (
                scatter.manifest.platform.clone(),
                scatter.manifest.project.clone(),
                scatter.manifest.storage.clone(),
                scatter.manifest.partitions.len(),
                scatter.present_files.len(),
                scatter.missing_files.len(),
                scatter.partition_files.iter().map(|reference| ScatterFileReferenceSummary {
                    partition_name: reference.partition_name.clone(),
                    file_name: reference.file_name.clone(),
                    present: reference.present,
                    referenced_by_partitions: reference.referenced_by_partitions,
                }).collect(),
            ),
            None => (None, None, None, 0, 0, 0, Vec::new()),
        };

        Ok(FirmwareSummary {
            archive_size: report.archive_size,
            sha256: report.sha256,
            entries: report.entries.len(),
            expanded_size: report.total_uncompressed_size,
            case_insensitive_collisions: report.case_insensitive_collisions,
            scatter_platform,
            scatter_project,
            scatter_storage,
            scatter_partitions,
            downloadable_images_present,
            downloadable_images_missing,
            scatter_file_references,
            flashfile_root,
            flashfile_element_count,
            flashfile_operations,
            flashfile_partitions,
            flashfile_references,
            flashfile_files_present,
            flashfile_files_missing,
            authenticity: "Não verificada — inventário não autentica firmware",
            write_operations_enabled: false,
        })
    })
    .await
    .map_err(|_| "Falha interna durante a inspeção do firmware.".to_owned())?
}

#[tauri::command]
async fn verify_firmware_payload(path: String) -> Result<PayloadVerificationSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let firmware_path = PathBuf::from(path);
        if !firmware_path.is_file() {
            return Err("O caminho informado não é um arquivo regular.".to_owned());
        }

        let report = verify_zip_payload(&firmware_path)
            .map_err(|_| "A verificação integral falhou: o ZIP contém payload ilegível, CRC divergente ou tamanhos inconsistentes.".to_owned())?;

        Ok(PayloadVerificationSummary {
            verified_entries: report.verified_entries,
            verified_uncompressed_bytes: report.verified_uncompressed_bytes,
            authenticity: "Não verificada — CRC-32 não autentica o firmware",
        })
    })
    .await
    .map_err(|_| "Falha interna durante a verificação integral do ZIP.".to_owned())?
}

#[tauri::command]
async fn inspect_sparse_images(path: String) -> Result<Vec<SparseEntrySummary>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let firmware_path = PathBuf::from(path);
        if !firmware_path.is_file() {
            return Err("O caminho informado não é um arquivo regular.".to_owned());
        }

        let reports = inspect_xt2055_sparse_entries(&firmware_path).map_err(|error| {
            match error {
                FirmwareInspectionError::SparseParse(SparseParseError::InvalidChecksum) => {
                    "CRC32 interno Sparse divergente: o conteúdo lógico da imagem não corresponde ao checksum declarado.".to_owned()
                }
                FirmwareInspectionError::SparseParse(SparseParseError::Io)
                | FirmwareInspectionError::SparseEntryReadFailed => {
                    "Falha ao ler uma imagem Sparse ou validar o CRC da entrada ZIP.".to_owned()
                }
                _ => "Falha estrutural ao analisar as imagens Sparse selecionadas. Verifique o ZIP e as entradas.".to_owned(),
            }
        })?;

        Ok(reports.into_iter().map(|entry| {
            let report = entry.report;
            SparseEntrySummary {
                name: entry.name,
                present: entry.present,
                format: report.as_ref().map(|_| "Android Sparse v1.x"),
                block_size: report.as_ref().map(|item| item.block_size),
                total_blocks: report.as_ref().map(|item| item.total_blocks),
                logical_size: report.as_ref().map(|item| item.logical_size),
                raw_chunks: report.as_ref().map(|item| item.raw_chunks),
                raw_blocks: report.as_ref().map(|item| item.raw_blocks),
                fill_chunks: report.as_ref().map(|item| item.fill_chunks),
                fill_blocks: report.as_ref().map(|item| item.fill_blocks),
                dont_care_chunks: report.as_ref().map(|item| item.dont_care_chunks),
                dont_care_blocks: report.as_ref().map(|item| item.dont_care_blocks),
                crc32_chunks_validated: report.as_ref().map(|item| item.crc32_chunks_validated),
                image_checksum: report.as_ref().map(|item| item.image_checksum),
                image_checksum_status: report.as_ref().map(|item| item.image_checksum_status),
            }
        }).collect())
    })
    .await
    .map_err(|_| "Falha interna durante a análise Sparse.".to_owned())?
}

#[tauri::command]
async fn inspect_preflight(path: String) -> Result<PreflightSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let firmware_path = PathBuf::from(path);
        if !firmware_path.is_file() {
            return Err("O caminho informado não é um arquivo regular.".to_owned());
        }

        let firmware = inspect_zip_package(&firmware_path)
            .map_err(|_| "Não foi possível inspecionar o ZIP para o preflight.".to_owned())?;

        let adb_devices = discover_adb_devices()
            .map_err(|_| "Não foi possível consultar ADB. Verifique os platform-tools.".to_owned())?;
        let report = if adb_devices.len() == 1 {
            let selected = select_adb_device(&adb_devices[0])
                .map_err(|_| "O dispositivo ADB não está autorizado. Não é possível coletar a identidade.".to_owned())?;
            let identity = read_device_identity(&selected)
                .map_err(|_| "Falha ao coletar as propriedades de identidade permitidas via ADB.".to_owned())?;
            evaluate_firmware_preflight(&identity, &firmware)
        } else if adb_devices.len() > 1 {
            return Err("Mais de um dispositivo ADB foi encontrado. Conecte somente o aparelho que deseja avaliar.".to_owned());
        } else {
            let fastboot_devices = discover_fastboot_devices()
                .map_err(|_| "Não foi possível consultar Fastboot. Verifique os platform-tools.".to_owned())?;
            if fastboot_devices.len() != 1 {
                return Err(if fastboot_devices.is_empty() {
                    "Nenhum dispositivo ADB ou Fastboot encontrado. Inicie o Android ou entre no Bootloader.".to_owned()
                } else {
                    "Mais de um dispositivo Fastboot foi encontrado. Conecte somente o aparelho que deseja avaliar.".to_owned()
                });
            }
            let selected = select_fastboot_device(&fastboot_devices[0])
                .map_err(|_| "O dispositivo Fastboot detectado não passou pela validação.".to_owned())?;
            let identity = read_fastboot_identity(&selected)
                .map_err(|_| "Falha ao ler product/unlocked via Fastboot.".to_owned())?;
            evaluate_fastboot_firmware_preflight(&identity, &firmware)
        };


        let disposition = match report.disposition {
            PreflightDisposition::MetadataConsistent => "Metadados consistentes — não é autorização de flash",
            PreflightDisposition::Mismatch => "Divergência de metadados",
            PreflightDisposition::Incomplete => "Verificação incompleta",
        };
        let checks = report.checks.into_iter().map(|check| PreflightCheckSummary {
            name: check.name,
            status: match check.status {
                CheckStatus::Match => "match",
                CheckStatus::Mismatch => "mismatch",
                CheckStatus::Unknown => "unknown",
                CheckStatus::Warning => "warning",
                CheckStatus::Information => "information",
            },
            expected: check.expected,
            observed: check.observed,
            detail: check.detail,
        }).collect();

        Ok(PreflightSummary {
            disposition,
            checks,
            authenticity: "Não verificada — nenhuma autenticação Motorola foi executada",
            write_operations_enabled: false,
        })
    })
    .await
    .map_err(|_| "Falha interna durante o preflight.".to_owned())?
}

#[tauri::command]
async fn inspect_da_container(path: String) -> Result<DaContainerSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        const MAX_DA_BYTES: u64 = 128 * 1024 * 1024;
        let artifact_path = PathBuf::from(path);
        let metadata = std::fs::metadata(&artifact_path)
            .map_err(|_| "Não foi possível acessar o arquivo DA selecionado.".to_owned())?;
        if !metadata.is_file() || metadata.len() > MAX_DA_BYTES {
            return Err("O DA precisa ser um arquivo regular de até 128 MiB.".to_owned());
        }

        let mut bytes = Vec::new();
        std::fs::File::open(&artifact_path)
            .and_then(|file| file.take(MAX_DA_BYTES + 1).read_to_end(&mut bytes))
            .map_err(|_| "Falha ao ler o arquivo DA.".to_owned())?;
        if bytes.len() as u64 > MAX_DA_BYTES {
            return Err("O arquivo DA excedeu o limite de 128 MiB durante a leitura.".to_owned());
        }

        let report = inspect_da_container_bytes(&bytes, &[0x0766, 0x6765])
            .map_err(|error| format!("Container DADA não validado: {error:?}"))?;
        Ok(DaContainerSummary {
            file_size: report.file_size,
            matched_hw_codes: report.matched_hw_codes,
            entries: report.entries.into_iter().map(|entry| DaEntrySummary {
                entry_offset: entry.entry_offset,
                hw_code: entry.hw_code,
                hw_sub_code: entry.hw_sub_code,
                section_count: entry.section_count,
                sections: entry.sections.into_iter().map(|section| DaSectionSummary {
                    file_offset: section.file_offset,
                    file_size: section.file_size,
                    load_address: section.load_address,
                    signature_size: section.signature_size,
                }).collect(),
            }).collect(),
            signature_validation: report.signature_validation,
            device_compatibility: report.device_compatibility,
            artifact_executed: report.artifact_executed,
        })
    })
    .await
    .map_err(|_| "Falha interna durante a análise do container DA.".to_owned())?
}

#[tauri::command]
async fn inspect_da_artifact(path: String) -> Result<ArtifactSummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let artifact_path = PathBuf::from(path);
        if !artifact_path.is_file() {
            return Err("O caminho informado não é um arquivo regular.".to_owned());
        }
        let report = inspect_artifact(&artifact_path)
            .map_err(|_| "Não foi possível ler o artefato selecionado.".to_owned())?;
        Ok(ArtifactSummary {
            file_size: report.file_size,
            sha256: report.sha256,
            digest_scope: report.digest_scope,
            provenance_status: report.provenance_status,
            header_hex: report.header_hex,
            detected_format: report.detected_format,
            classification: report.classification,
            artifact_kind: report.artifact_kind,
            platform_markers: report.platform_markers,
            marker_offsets: report
                .marker_offsets
                .into_iter()
                .map(|entry| ArtifactMarkerOffsetSummary {
                    marker: entry.marker,
                    offset: entry.offset,
                })
                .collect(),
            compatibility: report.compatibility,
            structural_validation: report.structural_validation,
            hwcode_verified: report.hwcode_verified,
            device_compatibility_verified: report.device_compatibility_verified,
            service_authorization_verified: report.service_authorization_verified,
            artifact_executed: report.artifact_executed,
        })
    })
    .await
    .map_err(|_| "Falha interna durante a inspeção do artefato.".to_owned())?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![discover_devices, inspect_mediatek_usb, identify_mediatek_preloader, observe_mediatek_usb_window, inspect_firmware, verify_firmware_payload, inspect_sparse_images, inspect_preflight, inspect_da_artifact, inspect_da_container])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o aplicativo Tauri");
}
