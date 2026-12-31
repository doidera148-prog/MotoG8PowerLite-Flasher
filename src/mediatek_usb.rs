//! Passive USB descriptor observation for MediaTek service-mode devices.
//!
//! This module never opens a USB device handle, claims an interface, sends a
//! control/bulk transfer, or reads a USB serial-number string.

use rusb::{Context, UsbContext};

const MEDIATEK_VENDOR_ID: u16 = 0x0e8d;
const MT65XX_PRELOADER_PRODUCT_ID: u16 = 0x2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaTekUsbStage {
    PreloaderObserved,
    Ambiguous,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTekUsbInterface {
    pub configuration: u8,
    pub interface_number: u8,
    pub alternate_setting: u8,
    pub class_code: u8,
    pub subclass_code: u8,
    pub protocol_code: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaTekUsbDevice {
    pub vendor_id: u16,
    pub product_id: u16,
    pub stage: MediaTekUsbStage,
    pub interfaces: Vec<MediaTekUsbInterface>,
    pub descriptor_warnings: Vec<String>,
}

/// Enumerate MediaTek VID devices using descriptors only. No device is opened.
pub fn discover_mediatek_usb_devices() -> Result<Vec<MediaTekUsbDevice>, String> {
    let context =
        Context::new().map_err(|_| "Não foi possível inicializar a enumeração USB.".to_owned())?;
    let devices = context
        .devices()
        .map_err(|_| "Não foi possível enumerar dispositivos USB.".to_owned())?;
    let mut observations = Vec::new();

    for device in devices.iter() {
        let descriptor = device.device_descriptor().map_err(|_| {
            "Falha ao ler um descritor USB; a enumeração foi interrompida.".to_owned()
        })?;

        if descriptor.vendor_id() != MEDIATEK_VENDOR_ID {
            continue;
        }

        let mut interfaces = Vec::new();
        let mut descriptor_warnings = Vec::new();
        for configuration_index in 0..descriptor.num_configurations() {
            let configuration = match device.config_descriptor(configuration_index) {
                Ok(configuration) => configuration,
                Err(_) => {
                    descriptor_warnings.push(format!(
                        "Não foi possível ler a configuração USB {configuration_index}."
                    ));
                    continue;
                }
            };

            for interface in configuration.interfaces() {
                for alternate in interface.descriptors() {
                    interfaces.push(MediaTekUsbInterface {
                        configuration: configuration_index,
                        interface_number: alternate.interface_number(),
                        alternate_setting: alternate.setting_number(),
                        class_code: alternate.class_code(),
                        subclass_code: alternate.sub_class_code(),
                        protocol_code: alternate.protocol_code(),
                    });
                }
            }
        }

        observations.push(MediaTekUsbDevice {
            vendor_id: descriptor.vendor_id(),
            product_id: descriptor.product_id(),
            stage: classify_stage(descriptor.product_id()),
            interfaces,
            descriptor_warnings,
        });
    }

    Ok(observations)
}

fn classify_stage(product_id: u16) -> MediaTekUsbStage {
    if product_id == MT65XX_PRELOADER_PRODUCT_ID {
        MediaTekUsbStage::PreloaderObserved
    } else {
        MediaTekUsbStage::Ambiguous
    }
}

#[cfg(test)]
mod tests {
    use super::{classify_stage, MediaTekUsbStage};

    #[test]
    fn only_the_documented_preloader_pid_is_classified_as_preloader() {
        assert_eq!(classify_stage(0x2000), MediaTekUsbStage::PreloaderObserved);
        // Other MediaTek product IDs deliberately remain ambiguous until
        // there is authoritative, device-specific descriptor evidence.
        assert_eq!(classify_stage(0x2001), MediaTekUsbStage::Ambiguous);
    }
}
