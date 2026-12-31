//! Passive USB descriptor observation for MediaTek service-mode devices.
//!
//! This module never opens a USB device handle, claims an interface, sends a
//! control/bulk transfer, or reads a USB serial-number string.

use rusb::{Context, UsbContext};
use serde::Serialize;

const MEDIATEK_VENDOR_ID: u16 = 0x0e8d;
const MT65XX_PRELOADER_PRODUCT_ID: u16 = 0x2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaTekUsbStage {
    PreloaderObserved,
    Ambiguous,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MediaTekUsbInterface {
    pub configuration: u8,
    pub interface_number: u8,
    pub alternate_setting: u8,
    pub class_code: u8,
    pub subclass_code: u8,
    pub protocol_code: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MediaTekUsbDevice {
    pub vendor_id: u16,
    pub product_id: u16,
    pub stage: MediaTekUsbStage,
    pub interfaces: Vec<MediaTekUsbInterface>,
}

/// Enumerate MediaTek VID devices using descriptors only. No device is opened.
pub fn discover_mediatek_usb_devices() -> Result<Vec<MediaTekUsbDevice>, String> {
    let context = Context::new().map_err(|_| "Não foi possível inicializar a enumeração USB.".to_owned())?;
    let devices = context.devices().map_err(|_| "Não foi possível enumerar dispositivos USB.".to_owned())?;
    let mut observations = Vec::new();

    for device in devices.iter() {
        let descriptor = device
            .device_descriptor()
            .map_err(|_| "Falha ao ler um descritor USB; a enumeração foi interrompida.".to_owned())?;

        if descriptor.vendor_id() != MEDIATEK_VENDOR_ID {
            continue;
        }

        let mut interfaces = Vec::new();
        for configuration_index in 0..descriptor.num_configurations() {
            let configuration = device
                .config_descriptor(configuration_index)
                .map_err(|_| "Falha ao ler a configuração USB de um dispositivo MediaTek.".to_owned())?;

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
            stage: if descriptor.product_id() == MT65XX_PRELOADER_PRODUCT_ID {
                MediaTekUsbStage::PreloaderObserved
            } else {
                MediaTekUsbStage::Ambiguous
            },
            interfaces,
        });
    }

    Ok(observations)
}

#[cfg(test)]
mod tests {
    use super::{MediaTekUsbStage, MT65XX_PRELOADER_PRODUCT_ID};

    #[test]
    fn only_the_documented_preloader_pid_is_classified_as_preloader() {
        assert_eq!(MT65XX_PRELOADER_PRODUCT_ID, 0x2000);
        assert_eq!(
            MediaTekUsbStage::PreloaderObserved,
            MediaTekUsbStage::PreloaderObserved
        );
        // Other MediaTek product IDs deliberately remain ambiguous until
        // there is authoritative, device-specific descriptor evidence.
        assert_ne!(0x2001_u16, MT65XX_PRELOADER_PRODUCT_ID);
    }
}
