//! Passive USB descriptor observation for MediaTek service-mode devices.
//!
//! This module never opens a USB device handle, claims an interface, sends a
//! control/bulk transfer, or reads a USB serial-number string.

use rusb::{Context, UsbContext};
use std::collections::BTreeSet;
use std::thread;
use std::time::{Duration, Instant};

const MEDIATEK_VENDOR_ID: u16 = 0x0e8d;
const MT65XX_BROM_PRODUCT_ID: u16 = 0x0003;
const MT65XX_PRELOADER_PRODUCT_ID: u16 = 0x2000;
// Additional MediaTek Preloader IDs recognized by MTKClient's public USB table.
const MTKCLIENT_PRELOADER_PRODUCT_IDS: &[u16] = &[0x2001, 0x201d, 0x20ff, 0x3000, 0x6000];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaTekUsbStage {
    BootRomCandidate,
    PreloaderPidMatched,
    PreloaderCandidate,
    Ambiguous,
}

/// Active protocol/session state is deliberately separate from passive USB stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaTekUsbSessionState {
    NotAttempted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTekUsbEndpoint {
    pub address: u8,
    pub transfer_type: u8,
    pub max_packet_size: u16,
    pub interval: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTekUsbInterface {
    /// Zero-based index passed to rusb::Device::config_descriptor.
    pub configuration_index: u8,
    pub interface_number: u8,
    pub alternate_setting: u8,
    pub class_code: u8,
    pub subclass_code: u8,
    pub protocol_code: u8,
    pub endpoints: Vec<MediaTekUsbEndpoint>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTekUsbDevice {
    pub vendor_id: u16,
    pub product_id: u16,
    pub stage: MediaTekUsbStage,
    pub session_state: MediaTekUsbSessionState,
    pub interfaces: Vec<MediaTekUsbInterface>,
    pub descriptor_warnings: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaTekUsbObservationState {
    NotDetected,
    DevicesObserved,
    Inconclusive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTekUsbDiscovery {
    pub state: MediaTekUsbObservationState,
    pub devices: Vec<MediaTekUsbDevice>,
    pub warnings: Vec<String>,
}

struct UsbDeviceDescriptor {
    vendor_id: u16,
    product_id: u16,
    num_configurations: u8,
}

struct ReadableUsbDevice<T> {
    device: T,
    descriptor: UsbDeviceDescriptor,
}

struct DeviceDescriptorCollection<T> {
    devices: Vec<ReadableUsbDevice<T>>,
    warnings: Vec<String>,
}

/// Enumerate MediaTek VID devices using descriptors only. No device is opened.
pub fn discover_mediatek_usb_devices() -> Result<MediaTekUsbDiscovery, String> {
    let context =
        Context::new().map_err(|_| "Não foi possível inicializar a enumeração USB.".to_owned())?;
    discover_mediatek_usb_devices_with_context(&context)
}

fn discover_mediatek_usb_devices_with_context<T: UsbContext>(
    context: &T,
) -> Result<MediaTekUsbDiscovery, String> {
    let devices = context
        .devices()
        .map_err(|_| "Não foi possível enumerar dispositivos USB.".to_owned())?;

    let candidates = devices.iter().map(|device| {
        let descriptor = device
            .device_descriptor()
            .map(|descriptor| UsbDeviceDescriptor {
                vendor_id: descriptor.vendor_id(),
                product_id: descriptor.product_id(),
                num_configurations: descriptor.num_configurations(),
            })
            .map_err(|_| ());
        (device, descriptor)
    });
    let collection = collect_readable_device_descriptors(candidates);
    let mut observations = Vec::new();

    for readable in collection.devices {
        if readable.descriptor.vendor_id != MEDIATEK_VENDOR_ID {
            continue;
        }

        let configurations =
            (0..readable.descriptor.num_configurations).map(|configuration_index| {
                let device = &readable.device;
                let interfaces = device
                    .config_descriptor(configuration_index)
                    .map(|configuration| {
                        configuration
                            .interfaces()
                            .flat_map(|interface| interface.descriptors())
                            .map(|alternate| MediaTekUsbInterface {
                                configuration_index,
                                interface_number: alternate.interface_number(),
                                alternate_setting: alternate.setting_number(),
                                class_code: alternate.class_code(),
                                subclass_code: alternate.sub_class_code(),
                                protocol_code: alternate.protocol_code(),
                                endpoints: alternate
                                    .endpoint_descriptors()
                                    .map(|endpoint| MediaTekUsbEndpoint {
                                        address: endpoint.address(),
                                        transfer_type: match endpoint.transfer_type() {
                                            rusb::TransferType::Control => 0,
                                            rusb::TransferType::Isochronous => 1,
                                            rusb::TransferType::Bulk => 2,
                                            rusb::TransferType::Interrupt => 3,
                                        },
                                        max_packet_size: endpoint.max_packet_size(),
                                        interval: endpoint.interval(),
                                    })
                                    .collect(),
                            })
                            .collect()
                    })
                    .map_err(|_| ());
                (configuration_index, interfaces)
            });
        let (interfaces, descriptor_warnings) = collect_configuration_interfaces(configurations);

        observations.push(build_observation(
            readable.descriptor.vendor_id,
            readable.descriptor.product_id,
            interfaces,
            descriptor_warnings,
        ));
    }

    let state = classify_observation_state(observations.len(), collection.warnings.len());

    Ok(MediaTekUsbDiscovery {
        state,
        devices: observations,
        warnings: collection.warnings,
    })
}

fn discovery_has_descriptor_warnings(discovery: &MediaTekUsbDiscovery) -> bool {
    !discovery.warnings.is_empty()
        || discovery
            .devices
            .iter()
            .any(|device| !device.descriptor_warnings.is_empty())
}

fn classify_observation_state(
    device_count: usize,
    warning_count: usize,
) -> MediaTekUsbObservationState {
    if device_count > 0 {
        MediaTekUsbObservationState::DevicesObserved
    } else if warning_count > 0 {
        MediaTekUsbObservationState::Inconclusive
    } else {
        MediaTekUsbObservationState::NotDetected
    }
}

/// Keep readable devices when an individual device descriptor cannot be read.
fn collect_readable_device_descriptors<T>(
    candidates: impl IntoIterator<Item = (T, Result<UsbDeviceDescriptor, ()>)>,
) -> DeviceDescriptorCollection<T> {
    let mut devices = Vec::new();
    let mut warnings = Vec::new();

    for (device, result) in candidates {
        match result {
            Ok(descriptor) => devices.push(ReadableUsbDevice { device, descriptor }),
            Err(()) => warnings.push(
                "Um dispositivo USB foi enumerado, mas seu descritor principal não pôde ser lido; ele foi ignorado.".to_owned(),
            ),
        }
    }

    DeviceDescriptorCollection { devices, warnings }
}

/// Preserve readable configurations when an individual USB configuration fails.
fn collect_configuration_interfaces(
    configurations: impl IntoIterator<Item = (u8, Result<Vec<MediaTekUsbInterface>, ()>)>,
) -> (Vec<MediaTekUsbInterface>, Vec<String>) {
    let mut interfaces = Vec::new();
    let mut warnings = Vec::new();

    for (configuration_index, result) in configurations {
        match result {
            Ok(mut configuration_interfaces) => interfaces.append(&mut configuration_interfaces),
            Err(()) => warnings.push(format!(
                "Não foi possível ler a configuração USB {configuration_index}."
            )),
        }
    }

    (interfaces, warnings)
}

fn build_observation(
    vendor_id: u16,
    product_id: u16,
    interfaces: Vec<MediaTekUsbInterface>,
    descriptor_warnings: Vec<String>,
) -> MediaTekUsbDevice {
    MediaTekUsbDevice {
        vendor_id,
        product_id,
        stage: classify_stage(vendor_id, product_id),
        session_state: MediaTekUsbSessionState::NotAttempted,
        interfaces,
        descriptor_warnings,
    }
}

/// Return true only when an interface exposes both bulk directions.
pub fn interface_has_bulk_in_out_pair(interface: &MediaTekUsbInterface) -> bool {
    let has_bulk_in = interface.endpoints.iter().any(|endpoint| {
        endpoint.transfer_type == 0x02
            && endpoint.address & 0x0f != 0
            && endpoint.address & 0x70 == 0
            && endpoint.address & 0x80 != 0
    });
    let has_bulk_out = interface.endpoints.iter().any(|endpoint| {
        endpoint.transfer_type == 0x02
            && endpoint.address & 0x0f != 0
            && endpoint.address & 0x70 == 0
            && endpoint.address & 0x80 == 0
    });

    has_bulk_in && has_bulk_out
}

fn classify_stage(vendor_id: u16, product_id: u16) -> MediaTekUsbStage {
    if vendor_id != MEDIATEK_VENDOR_ID {
        MediaTekUsbStage::Ambiguous
    } else if product_id == MT65XX_BROM_PRODUCT_ID {
        MediaTekUsbStage::BootRomCandidate
    } else if product_id == MT65XX_PRELOADER_PRODUCT_ID {
        MediaTekUsbStage::PreloaderPidMatched
    } else if MTKCLIENT_PRELOADER_PRODUCT_IDS.contains(&product_id) {
        MediaTekUsbStage::PreloaderCandidate
    } else {
        MediaTekUsbStage::Ambiguous
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTekUsbHotplugEvent {
    pub elapsed_ms: u64,
    pub connected: Vec<(u16, u16)>,
    pub disconnected: Vec<(u16, u16)>,
    pub present: Vec<(u16, u16)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTekUsbTimeline {
    pub elapsed_ms: u64,
    pub samples: usize,
    pub brom_candidate_samples: usize,
    pub preloader_samples: usize,
    pub inconclusive_samples: usize,
    pub brom_first_seen_ms: Option<u64>,
    pub brom_last_seen_ms: Option<u64>,
    pub brom_observed_span_ms: Option<u64>,
    pub brom_disconnect_events: usize,
    pub preloader_after_brom_ms: Option<u64>,
    pub events: Vec<MediaTekUsbHotplugEvent>,
}

fn is_preloader_after_brom(
    brom_seen_before_or_now: bool,
    brom_present_now: bool,
    preloader_present_now: bool,
) -> bool {
    brom_seen_before_or_now && !brom_present_now && preloader_present_now
}

/// Observe USB enumeration for a bounded window. This only lists descriptors;
/// it never opens devices, claims interfaces, reads serials, or sends transfers.
pub fn observe_mediatek_usb_window(window: Duration) -> Result<MediaTekUsbTimeline, String> {
    const SAMPLE_INTERVAL: Duration = Duration::from_millis(20);
    const MAX_WINDOW: Duration = Duration::from_secs(15);

    if window < Duration::from_secs(1) || window > MAX_WINDOW {
        return Err("A janela de observação deve ficar entre 1 e 15 segundos.".to_owned());
    }

    let context =
        Context::new().map_err(|_| "Não foi possível inicializar a enumeração USB.".to_owned())?;
    let started = Instant::now();
    let deadline = started + window;
    let mut previous = BTreeSet::new();
    let mut events = Vec::new();
    let mut samples = 0;
    let mut brom_candidate_samples = 0;
    let mut preloader_samples = 0;
    let mut inconclusive_samples = 0;
    let mut brom_first_seen_ms = None;
    let mut brom_last_seen_ms = None;
    let mut brom_disconnect_events = 0;
    let mut brom_seen = false;
    let mut preloader_after_brom_ms = None;

    while Instant::now() < deadline {
        match discover_mediatek_usb_devices_with_context(&context) {
            Ok(discovery) => {
                samples += 1;
                if discovery.state == MediaTekUsbObservationState::Inconclusive
                    || discovery_has_descriptor_warnings(&discovery)
                {
                    // A readable MediaTek device does not make a partially failed
                    // descriptor sample fully conclusive.
                    inconclusive_samples += 1;
                }

                let current: BTreeSet<(u16, u16)> = discovery
                    .devices
                    .iter()
                    .map(|device| (device.vendor_id, device.product_id))
                    .collect();

                let sample_elapsed_ms = started.elapsed().as_millis() as u64;
                let brom_present = discovery
                    .devices
                    .iter()
                    .any(|device| device.stage == MediaTekUsbStage::BootRomCandidate);
                let preloader_present = discovery.devices.iter().any(|device| {
                    matches!(
                        device.stage,
                        MediaTekUsbStage::PreloaderPidMatched
                            | MediaTekUsbStage::PreloaderCandidate
                    )
                });
                if brom_present {
                    brom_candidate_samples += 1;
                    brom_first_seen_ms.get_or_insert(sample_elapsed_ms);
                    brom_last_seen_ms = Some(sample_elapsed_ms);
                    brom_seen = true;
                }
                if preloader_present {
                    preloader_samples += 1;
                    // Keep the BROM observation across empty/intermediate USB samples.
                    // A transient disconnect must not erase an already observed stage.
                    if preloader_after_brom_ms.is_none()
                        && is_preloader_after_brom(brom_seen, brom_present, preloader_present)
                    {
                        preloader_after_brom_ms = Some(sample_elapsed_ms);
                    }
                }

                if current != previous {
                    let connected = current.difference(&previous).copied().collect();
                    let disconnected: Vec<_> = previous.difference(&current).copied().collect();
                    if disconnected.contains(&(MEDIATEK_VENDOR_ID, MT65XX_BROM_PRODUCT_ID)) {
                        brom_disconnect_events += 1;
                    }
                    events.push(MediaTekUsbHotplugEvent {
                        elapsed_ms: sample_elapsed_ms,
                        connected,
                        disconnected,
                        present: current.iter().copied().collect(),
                    });
                    previous = current;
                }
            }
            Err(_) => {
                inconclusive_samples += 1;
            }
        }

        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        thread::sleep(SAMPLE_INTERVAL.min(remaining));
    }

    Ok(MediaTekUsbTimeline {
        elapsed_ms: started.elapsed().as_millis() as u64,
        samples,
        brom_candidate_samples,
        preloader_samples,
        inconclusive_samples,
        brom_first_seen_ms,
        brom_last_seen_ms,
        brom_observed_span_ms: brom_first_seen_ms
            .zip(brom_last_seen_ms)
            .map(|(first, last)| last.saturating_sub(first)),
        brom_disconnect_events,
        preloader_after_brom_ms,
        events,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        build_observation, classify_observation_state, classify_stage,
        collect_configuration_interfaces, collect_readable_device_descriptors,
        discovery_has_descriptor_warnings,
        interface_has_bulk_in_out_pair, is_preloader_after_brom, MediaTekUsbEndpoint,
        MediaTekUsbInterface, MediaTekUsbObservationState, MediaTekUsbSessionState,
        MediaTekUsbStage, UsbDeviceDescriptor,
    };

    #[test]
    fn bulk_transport_candidate_requires_both_in_and_out_endpoints() {
        let interface = |endpoints| MediaTekUsbInterface {
            configuration_index: 0,
            interface_number: 1,
            alternate_setting: 0,
            class_code: 0xff,
            subclass_code: 0,
            protocol_code: 0,
            endpoints,
        };
        let bulk_in = MediaTekUsbEndpoint {
            address: 0x81,
            transfer_type: 0x02,
            max_packet_size: 512,
            interval: 0,
        };
        let bulk_out = MediaTekUsbEndpoint {
            address: 0x02,
            transfer_type: 0x02,
            max_packet_size: 512,
            interval: 0,
        };
        let interrupt_in = MediaTekUsbEndpoint {
            address: 0x83,
            transfer_type: 0x03,
            max_packet_size: 16,
            interval: 1,
        };
        let endpoint_zero_in = MediaTekUsbEndpoint {
            address: 0x80,
            transfer_type: 0x02,
            max_packet_size: 64,
            interval: 0,
        };
        let endpoint_zero_out = MediaTekUsbEndpoint {
            address: 0x00,
            transfer_type: 0x02,
            max_packet_size: 64,
            interval: 0,
        };

        let reserved_address_bits = MediaTekUsbEndpoint {
            address: 0x91,
            transfer_type: 0x02,
            max_packet_size: 512,
            interval: 0,
        };

        assert!(interface_has_bulk_in_out_pair(&interface(vec![
            bulk_in.clone(),
            bulk_out.clone(),
        ])));
        assert!(!interface_has_bulk_in_out_pair(&interface(vec![
            bulk_in.clone()
        ])));
        assert!(!interface_has_bulk_in_out_pair(&interface(vec![
            bulk_in,
            interrupt_in,
        ])));
        // Endpoint zero is reserved for control transfers and is not a valid
        // bulk endpoint, regardless of the transfer type reported by libusb.
        assert!(!interface_has_bulk_in_out_pair(&interface(vec![
            endpoint_zero_in,
            endpoint_zero_out,
        ])));
        assert!(!interface_has_bulk_in_out_pair(&interface(vec![
            reserved_address_bits,
            bulk_out,
        ])));
    }

    #[test]
    fn preloader_transition_survives_intermediate_empty_usb_samples() {
        // The first sample observes BROM, a later sample is empty, then Preloader appears.
        assert!(is_preloader_after_brom(true, false, true));
        // Preloader before any BROM observation is not a BROM-to-Preloader transition.
        assert!(!is_preloader_after_brom(false, false, true));
        // Simultaneous presence is not a completed transition.
        assert!(!is_preloader_after_brom(true, true, true));
        // BROM without Preloader is not a transition.
        assert!(!is_preloader_after_brom(true, false, false));
    }

    #[test]
    fn partial_descriptor_failures_mark_timeline_samples_inconclusive() {
        use super::{discovery_has_descriptor_warnings, MediaTekUsbDiscovery};

        let device = build_observation(
            0x0e8d,
            0x2000,
            Vec::new(),
            vec!["Não foi possível ler a configuração USB 0.".to_owned()],
        );
        let discovery = MediaTekUsbDiscovery {
            // A device can be observed even when one of its configurations failed.
            state: MediaTekUsbObservationState::DevicesObserved,
            devices: vec![device],
            warnings: Vec::new(),
        };

        assert!(discovery_has_descriptor_warnings(&discovery));

        let clean_discovery = MediaTekUsbDiscovery {
            state: MediaTekUsbObservationState::DevicesObserved,
            devices: vec![build_observation(
                0x0e8d,
                0x2000,
                Vec::new(),
                Vec::new(),
            )],
            warnings: Vec::new(),
        };
        assert!(!discovery_has_descriptor_warnings(&clean_discovery));
    }

    #[test]
    fn observation_state_distinguishes_absence_from_inconclusive_enumeration() {
        assert_eq!(
            classify_observation_state(0, 0),
            MediaTekUsbObservationState::NotDetected
        );
        assert_eq!(
            classify_observation_state(0, 1),
            MediaTekUsbObservationState::Inconclusive
        );
        assert_eq!(
            classify_observation_state(1, 0),
            MediaTekUsbObservationState::DevicesObserved
        );
        // A readable device remains observable even if another descriptor failed.
        assert_eq!(
            classify_observation_state(1, 2),
            MediaTekUsbObservationState::DevicesObserved
        );
    }

    #[test]
    fn community_reported_brom_pid_is_only_a_candidate_and_preloader_pid_is_classified() {
        assert_eq!(
            classify_stage(0x0e8d, 0x0003),
            MediaTekUsbStage::BootRomCandidate
        );
        assert_eq!(
            classify_stage(0x0e8d, 0x2000),
            MediaTekUsbStage::PreloaderPidMatched
        );
        for pid in [0x2001, 0x201d, 0x20ff, 0x3000, 0x6000] {
            assert_eq!(
                classify_stage(0x0e8d, pid),
                MediaTekUsbStage::PreloaderCandidate
            );
        }
        // Unmapped MediaTek product IDs deliberately remain ambiguous.
        assert_eq!(classify_stage(0x0e8d, 0x2002), MediaTekUsbStage::Ambiguous);
        // A matching PID from another vendor must never be called a BROM candidate.
        assert_eq!(classify_stage(0x1234, 0x0003), MediaTekUsbStage::Ambiguous);
    }

    #[test]
    fn multiple_mediatek_devices_keep_independent_stage_classifications() {
        let product_ids = [0x0003, 0x2000, 0x2001, 0x0003];
        let stages: Vec<_> = product_ids
            .into_iter()
            .map(|pid| classify_stage(0x0e8d, pid))
            .collect();

        assert_eq!(
            stages,
            vec![
                MediaTekUsbStage::BootRomCandidate,
                MediaTekUsbStage::PreloaderPidMatched,
                MediaTekUsbStage::PreloaderCandidate,
                MediaTekUsbStage::BootRomCandidate,
            ]
        );
        assert_eq!(
            classify_observation_state(stages.len(), 0),
            MediaTekUsbObservationState::DevicesObserved
        );
    }

    #[test]
    fn every_passive_observation_starts_without_an_active_protocol_session() {
        for (vendor_id, product_id, expected_stage) in [
            (0x0e8d, 0x0003, MediaTekUsbStage::BootRomCandidate),
            (0x0e8d, 0x2000, MediaTekUsbStage::PreloaderPidMatched),
            (0x0e8d, 0x2001, MediaTekUsbStage::PreloaderCandidate),
            // A matching PID from another vendor must not become a BROM candidate.
            (0x1234, 0x0003, MediaTekUsbStage::Ambiguous),
        ] {
            let observation = build_observation(vendor_id, product_id, Vec::new(), Vec::new());

            assert_eq!(observation.stage, expected_stage);
            assert_eq!(
                observation.session_state,
                MediaTekUsbSessionState::NotAttempted
            );
        }
    }

    #[test]
    fn partial_device_descriptor_failure_preserves_readable_devices_and_warning() {
        let collection = collect_readable_device_descriptors(vec![
            (
                "device-a",
                Ok(UsbDeviceDescriptor {
                    vendor_id: 0x0e8d,
                    product_id: 0x2000,
                    num_configurations: 1,
                }),
            ),
            ("device-b", Err(())),
            (
                "device-c",
                Ok(UsbDeviceDescriptor {
                    vendor_id: 0x1234,
                    product_id: 0x5678,
                    num_configurations: 1,
                }),
            ),
        ]);

        assert_eq!(collection.devices.len(), 2);
        assert_eq!(collection.devices[0].device, "device-a");
        assert_eq!(collection.devices[0].descriptor.vendor_id, 0x0e8d);
        assert_eq!(collection.devices[1].device, "device-c");
        assert_eq!(collection.devices[1].descriptor.product_id, 0x5678);
        assert_eq!(collection.warnings.len(), 1);
        assert!(collection.warnings[0].contains("descritor principal"));
    }

    #[test]
    fn all_device_descriptor_failures_return_warnings_without_devices() {
        let collection =
            collect_readable_device_descriptors(vec![("device-a", Err(())), ("device-b", Err(()))]);

        assert!(collection.devices.is_empty());
        assert_eq!(collection.warnings.len(), 2);
    }

    #[test]
    fn partial_configuration_failure_preserves_other_interfaces_and_warning() {
        let interface = MediaTekUsbInterface {
            configuration_index: 0,
            interface_number: 1,
            alternate_setting: 0,
            class_code: 0xff,
            subclass_code: 0,
            protocol_code: 0,
            endpoints: vec![MediaTekUsbEndpoint {
                address: 0x81,
                transfer_type: 2,
                max_packet_size: 512,
                interval: 0,
            }],
        };

        let (interfaces, warnings) = collect_configuration_interfaces(vec![
            (0, Ok(vec![interface.clone()])),
            (1, Err(())),
            (2, Ok(Vec::new())),
        ]);

        assert_eq!(interfaces, vec![interface]);
        assert_eq!(warnings, vec!["Não foi possível ler a configuração USB 1."]);
    }

    #[test]
    fn all_configuration_failures_return_warnings_without_interfaces() {
        let (interfaces, warnings) =
            collect_configuration_interfaces(vec![(0, Err(())), (1, Err(()))]);

        assert!(interfaces.is_empty());
        assert_eq!(warnings.len(), 2);
    }
}
