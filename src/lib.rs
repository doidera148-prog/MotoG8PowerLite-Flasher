//! Read-only ADB and Fastboot discovery.
//!
//! This crate intentionally exposes no generic command runner and no write-capable
//! device operations. The only subprocess invocations are fixed discovery commands.

use std::io::{self, Read};

pub mod firmware;
pub mod flashfile;
pub mod preflight;
pub mod scatter;
pub mod sparse;
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::Duration;

use wait_timeout::ChildExt;

const COMMAND_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_CAPTURE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Adb,
    Fastboot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdbState {
    Device,
    Unauthorized,
    Offline,
    Recovery,
    Sideload,
    Bootloader,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedDevice {
    pub serial: String,
    pub transport: Transport,
    pub adb_state: Option<AdbState>,
    /// Additional fields from `adb devices -l`, when present.
    pub details: Vec<String>,
}

/// A selected ADB device whose transport and authorization state were validated.
///
/// Its serial is private so callers cannot construct this value from an arbitrary
/// string. Obtain it with `select_adb_device` after device discovery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedAdbDevice {
    serial: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ToolError {
    NotInstalled {
        tool: &'static str,
    },
    TimedOut {
        tool: &'static str,
    },
    FailedToStart {
        tool: &'static str,
        message: String,
    },
    Failed {
        tool: &'static str,
        code: Option<i32>,
        stderr: String,
    },
    OutputTooLarge {
        tool: &'static str,
    },
    InvalidOutput {
        tool: &'static str,
    },
    InvalidDeviceSerial,
    InvalidDeviceTransport,
    UnsupportedAdbDeviceState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryReport {
    pub adb: Result<Vec<DetectedDevice>, ToolError>,
    pub fastboot: Result<Vec<DetectedDevice>, ToolError>,
}

#[derive(Debug)]
struct CapturedOutput {
    bytes: Vec<u8>,
    truncated: bool,
}

fn read_bounded<R: Read>(mut reader: R) -> io::Result<CapturedOutput> {
    let mut captured = Vec::new();
    let mut truncated = false;
    let mut buffer = [0_u8; 4096];

    loop {
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            break;
        }

        let remaining = MAX_CAPTURE_BYTES.saturating_sub(captured.len());
        let keep = remaining.min(count);
        captured.extend_from_slice(&buffer[..keep]);
        truncated |= keep < count;
        // Continue draining after the limit so the child cannot block on a full pipe.
    }

    Ok(CapturedOutput {
        bytes: captured,
        truncated,
    })
}

fn join_reader(
    reader: thread::JoinHandle<io::Result<CapturedOutput>>,
) -> io::Result<CapturedOutput> {
    reader
        .join()
        .map_err(|_| io::Error::other("output reader thread panicked"))?
}

fn run_fixed_command(
    tool: &'static str,
    args: &[&str],
) -> Result<(ExitStatus, String, String), ToolError> {
    let mut child = Command::new(tool)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                ToolError::NotInstalled { tool }
            } else {
                ToolError::FailedToStart {
                    tool,
                    message: error.to_string(),
                }
            }
        })?;

    let stdout = child
        .stdout
        .take()
        .ok_or(ToolError::InvalidOutput { tool })?;
    let stderr = child
        .stderr
        .take()
        .ok_or(ToolError::InvalidOutput { tool })?;

    let stdout_reader = thread::spawn(move || read_bounded(stdout));
    let stderr_reader = thread::spawn(move || read_bounded(stderr));

    let status = match child.wait_timeout(COMMAND_TIMEOUT) {
        Ok(Some(status)) => status,
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = join_reader(stdout_reader);
            let _ = join_reader(stderr_reader);
            return Err(ToolError::TimedOut { tool });
        }
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = join_reader(stdout_reader);
            let _ = join_reader(stderr_reader);
            return Err(ToolError::FailedToStart {
                tool,
                message: error.to_string(),
            });
        }
    };

    let stdout = join_reader(stdout_reader).map_err(|error| ToolError::FailedToStart {
        tool,
        message: error.to_string(),
    })?;
    let stderr = join_reader(stderr_reader).map_err(|error| ToolError::FailedToStart {
        tool,
        message: error.to_string(),
    })?;

    if stdout.truncated || stderr.truncated {
        return Err(ToolError::OutputTooLarge { tool });
    }

    Ok((
        status,
        String::from_utf8_lossy(&stdout.bytes).into_owned(),
        String::from_utf8_lossy(&stderr.bytes).into_owned(),
    ))
}

fn ensure_success(tool: &'static str, status: ExitStatus, stderr: String) -> Result<(), ToolError> {
    if status.success() {
        Ok(())
    } else {
        Err(ToolError::Failed {
            tool,
            code: status.code(),
            stderr: stderr.trim().to_owned(),
        })
    }
}

/// Enumerate ADB-visible devices using the fixed, read-only `adb devices -l` command.
pub fn discover_adb_devices() -> Result<Vec<DetectedDevice>, ToolError> {
    let (status, stdout, stderr) = run_fixed_command("adb", &["devices", "-l"])?;
    ensure_success("adb", status, stderr)?;
    parse_adb_devices(&stdout)
}

/// Enumerate Fastboot-visible devices using the fixed, read-only `fastboot devices` command.
pub fn discover_fastboot_devices() -> Result<Vec<DetectedDevice>, ToolError> {
    let (status, stdout, stderr) = run_fixed_command("fastboot", &["devices"])?;
    ensure_success("fastboot", status, stderr)?;
    parse_fastboot_devices(&stdout)
}

/// Run both discovery methods independently; failure of one does not hide the other.
pub fn discover_devices() -> DiscoveryReport {
    DiscoveryReport {
        adb: discover_adb_devices(),
        fastboot: discover_fastboot_devices(),
    }
}

fn parse_adb_devices(output: &str) -> Result<Vec<DetectedDevice>, ToolError> {
    let mut devices = Vec::new();

    for line in output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        if line.starts_with("List of devices attached") {
            continue;
        }

        let mut fields = line.split_whitespace();
        let Some(serial) = fields.next() else {
            continue;
        };
        let Some(state_text) = fields.next() else {
            continue;
        };

        let state = match state_text {
            "device" => AdbState::Device,
            "unauthorized" => AdbState::Unauthorized,
            "offline" => AdbState::Offline,
            "recovery" => AdbState::Recovery,
            "sideload" => AdbState::Sideload,
            "bootloader" => AdbState::Bootloader,
            other => AdbState::Unknown(other.to_owned()),
        };

        devices.push(DetectedDevice {
            serial: serial.to_owned(),
            transport: Transport::Adb,
            adb_state: Some(state),
            details: fields.map(str::to_owned).collect(),
        });
    }

    Ok(devices)
}

fn parse_fastboot_devices(output: &str) -> Result<Vec<DetectedDevice>, ToolError> {
    let mut devices = Vec::new();

    for line in output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let mut fields = line.split_whitespace();
        let Some(serial) = fields.next() else {
            continue;
        };

        devices.push(DetectedDevice {
            serial: serial.to_owned(),
            transport: Transport::Fastboot,
            adb_state: None,
            details: fields.map(str::to_owned).collect(),
        });
    }

    Ok(devices)
}

/// A selected Fastboot device whose serial came from discovery and passed validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedFastbootDevice {
    serial: String,
}

/// Read-only identity observations returned by Fastboot getvar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastbootIdentity {
    pub product: Option<String>,
    pub unlocked: Option<String>,
}

fn fastboot_getvar_args<'a>(serial: &'a str, variable: &'a str) -> [&'a str; 4] {
    ["-s", serial, "getvar", variable]
}

/// Select a discovered Fastboot device without exposing its serial to callers.
pub fn select_fastboot_device(
    device: &DetectedDevice,
) -> Result<SelectedFastbootDevice, ToolError> {
    if device.transport != Transport::Fastboot {
        return Err(ToolError::InvalidDeviceTransport);
    }
    validate_adb_serial(&device.serial)?;
    Ok(SelectedFastbootDevice {
        serial: device.serial.clone(),
    })
}

fn parse_fastboot_getvar(output: &str, variable: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let line = line.trim();
        let line = line.strip_prefix("(bootloader)").unwrap_or(line).trim();
        let (name, value) = line.split_once(':')?;
        if name.trim() == variable {
            let value = value.trim();
            (!value.is_empty()).then(|| value.to_owned())
        } else {
            None
        }
    })
}

/// Read only the fixed Fastboot variables needed for device/firmware identification.
pub fn read_fastboot_identity(
    device: &SelectedFastbootDevice,
) -> Result<FastbootIdentity, ToolError> {
    let read_variable = |variable: &'static str| {
        let args = fastboot_getvar_args(&device.serial, variable);
        let (status, stdout, stderr) = run_fixed_command("fastboot", &args)?;
        ensure_success("fastboot", status, stderr.clone())?;
        let output = format!("{stdout}\n{stderr}");
        Ok(parse_fastboot_getvar(&output, variable))
    };

    Ok(FastbootIdentity {
        product: read_variable("product")?,
        unlocked: read_variable("unlocked")?,
    })
}

/// A single Android property captured through the fixed, read-only ADB getprop command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyObservation {
    pub property: &'static str,
    pub value: String,
}

/// Allowlisted identity properties collected from a selected, authorized ADB device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceIdentity {
    pub properties: Vec<PropertyObservation>,
}

const IDENTITY_PROPERTIES: &[&str] = &[
    "ro.product.model",
    "ro.product.device",
    "ro.product.manufacturer",
    "ro.product.name",
    "ro.product.vendor.model",
    "ro.product.vendor.device",
    "ro.product.board",
    "ro.board.platform",
    "ro.boot.hardware.sku",
    "ro.boot.product.hardware.sku",
    "ro.build.fingerprint",
    "ro.build.version.full",
    "ro.product.sw.internal.version",
    "ro.versions.internal_sw_ver",
    "gsm.version.baseband",
    "ro.vendor.mtk_md1_support",
    "vendor.mtk.md1.status",
    "persist.radio.multisim.config",
    "ro.build.version.release",
    "ro.build.version.security_patch",
    "ro.bootloader",
    "ro.boot.flash.locked",
    "ro.boot.vbmeta.device_state",
];

fn validate_adb_serial(serial: &str) -> Result<(), ToolError> {
    if serial.is_empty()
        || serial.len() > 128
        || serial
            .chars()
            .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(ToolError::InvalidDeviceSerial);
    }
    Ok(())
}

/// Validate a discovered device before allowing ADB identity queries.
///
/// Only the normal `device` state is accepted. Fastboot, recovery, unauthorized,
/// offline, and unknown states are rejected.
pub fn select_adb_device(device: &DetectedDevice) -> Result<SelectedAdbDevice, ToolError> {
    if device.transport != Transport::Adb {
        return Err(ToolError::InvalidDeviceTransport);
    }

    if device.adb_state != Some(AdbState::Device) {
        return Err(ToolError::UnsupportedAdbDeviceState);
    }

    validate_adb_serial(&device.serial)?;

    Ok(SelectedAdbDevice {
        serial: device.serial.clone(),
    })
}

fn identity_command_args<'a>(serial: &'a str, property: &'a str) -> [&'a str; 5] {
    ["-s", serial, "shell", "getprop", property]
}

/// Collect a fixed allowlist of read-only Android properties for a selected ADB device.
///
/// Obtain the selection with `select_adb_device` after `discover_adb_devices`.
/// No caller-provided property name or shell command is accepted.
pub fn read_device_identity(device: &SelectedAdbDevice) -> Result<DeviceIdentity, ToolError> {
    let mut properties = Vec::with_capacity(IDENTITY_PROPERTIES.len());
    for property in IDENTITY_PROPERTIES {
        let args = identity_command_args(&device.serial, property);
        let (status, stdout, stderr) = run_fixed_command("adb", &args)?;
        ensure_success("adb", status, stderr)?;
        properties.push(PropertyObservation {
            property,
            value: stdout.trim().to_owned(),
        });
    }

    Ok(DeviceIdentity { properties })
}

#[cfg(test)]
mod tests {
    use super::{
        identity_command_args, parse_adb_devices, parse_fastboot_devices, parse_fastboot_getvar,
        read_bounded, select_adb_device, select_fastboot_device, validate_adb_serial, AdbState,
        DetectedDevice, ToolError, Transport, IDENTITY_PROPERTIES, MAX_CAPTURE_BYTES,
    };
    use std::io::Cursor;

    #[test]
    fn bounded_reader_preserves_output_within_limit() {
        let output = b"read-only diagnostic output";
        let captured = read_bounded(Cursor::new(output)).expect("read cursor");

        assert_eq!(captured.bytes, output);
        assert!(!captured.truncated);
    }

    #[test]
    fn bounded_reader_detects_output_over_limit() {
        let output = vec![b'x'; MAX_CAPTURE_BYTES + 1];
        let captured = read_bounded(Cursor::new(output)).expect("read oversized cursor");

        assert_eq!(captured.bytes.len(), MAX_CAPTURE_BYTES);
        assert!(captured.truncated);
    }

    #[test]
    fn identity_command_uses_only_fixed_getprop_arguments() {
        assert_eq!(
            identity_command_args("TEST-SERIAL", "ro.product.model"),
            ["-s", "TEST-SERIAL", "shell", "getprop", "ro.product.model"]
        );
        assert!(IDENTITY_PROPERTIES.contains(&"ro.product.model"));
        assert!(IDENTITY_PROPERTIES.contains(&"ro.build.version.full"));
        assert!(IDENTITY_PROPERTIES.contains(&"gsm.version.baseband"));
        assert!(IDENTITY_PROPERTIES.contains(&"ro.vendor.mtk_md1_support"));
        assert!(!IDENTITY_PROPERTIES.iter().any(|property| {
            property.to_ascii_lowercase().contains("imei")
                || property.to_ascii_lowercase().contains("serial")
        }));
    }

    #[test]
    fn accepts_normal_adb_serials() {
        assert!(validate_adb_serial("ZX1A123456").is_ok());
        assert!(validate_adb_serial("192.0.2.10:5555").is_ok());
    }

    #[test]
    fn rejects_empty_or_argument_injection_adb_serials() {
        assert_eq!(validate_adb_serial(""), Err(ToolError::InvalidDeviceSerial));
        assert_eq!(
            validate_adb_serial("device\nunauthorized"),
            Err(ToolError::InvalidDeviceSerial)
        );
        assert_eq!(
            validate_adb_serial("serial with spaces"),
            Err(ToolError::InvalidDeviceSerial)
        );
    }

    #[test]
    fn selects_only_normal_authorized_adb_devices() {
        let device = DetectedDevice {
            serial: "ZX1A123456".to_owned(),
            transport: Transport::Adb,
            adb_state: Some(AdbState::Device),
            details: Vec::new(),
        };

        let selected = select_adb_device(&device).expect("authorized ADB device");
        assert_eq!(selected.serial, "ZX1A123456");
    }

    #[test]
    fn rejects_fastboot_devices_for_adb_identity() {
        let device = DetectedDevice {
            serial: "ZX1A123456".to_owned(),
            transport: Transport::Fastboot,
            adb_state: None,
            details: Vec::new(),
        };

        assert_eq!(
            select_adb_device(&device),
            Err(ToolError::InvalidDeviceTransport)
        );
    }

    #[test]
    fn rejects_unauthorized_offline_and_missing_adb_states() {
        for state in [
            Some(AdbState::Unauthorized),
            Some(AdbState::Offline),
            Some(AdbState::Recovery),
            Some(AdbState::Sideload),
            Some(AdbState::Bootloader),
            Some(AdbState::Unknown("unknown".to_owned())),
            None,
        ] {
            let device = DetectedDevice {
                serial: "ZX1A123456".to_owned(),
                transport: Transport::Adb,
                adb_state: state,
                details: Vec::new(),
            };

            assert_eq!(
                select_adb_device(&device),
                Err(ToolError::UnsupportedAdbDeviceState)
            );
        }
    }

    #[test]
    fn rejects_invalid_serial_in_detected_device() {
        let device = DetectedDevice {
            serial: "bad serial".to_owned(),
            transport: Transport::Adb,
            adb_state: Some(AdbState::Device),
            details: Vec::new(),
        };

        assert_eq!(
            select_adb_device(&device),
            Err(ToolError::InvalidDeviceSerial)
        );
    }

    #[test]
    fn parses_adb_devices_and_states() {
        let output = concat!(
            "List of devices attached\n",
            "ZX1A123456 device product:XT2055 model:XT2055-2\n",
            "ZX1B123456 unauthorized usb:1-2\n",
            "ZX1C123456 offline\n",
        );

        let devices = parse_adb_devices(output).expect("valid ADB output");

        assert_eq!(devices.len(), 3);
        assert_eq!(devices[0].serial, "ZX1A123456");
        assert_eq!(devices[0].transport, Transport::Adb);
        assert_eq!(devices[0].adb_state, Some(AdbState::Device));
        assert_eq!(devices[0].details, ["product:XT2055", "model:XT2055-2"]);
        assert_eq!(devices[1].adb_state, Some(AdbState::Unauthorized));
        assert_eq!(devices[2].adb_state, Some(AdbState::Offline));
    }

    #[test]
    fn ignores_adb_header_and_empty_lines() {
        let devices =
            parse_adb_devices("List of devices attached\n\n").expect("empty device list is valid");
        assert!(devices.is_empty());
    }

    #[test]
    fn parses_fastboot_devices() {
        let devices = parse_fastboot_devices("ABC123\tfastboot\nDEF456 fastboot\n")
            .expect("valid Fastboot output");

        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].serial, "ABC123");
        assert_eq!(devices[0].transport, Transport::Fastboot);
        assert_eq!(devices[0].details, ["fastboot"]);
    }

    #[test]
    fn selects_only_discovered_fastboot_devices() {
        let device = DetectedDevice {
            serial: "ZX1A123456".to_owned(),
            transport: Transport::Fastboot,
            adb_state: None,
            details: Vec::new(),
        };
        let selected = select_fastboot_device(&device).expect("discovered Fastboot device");
        assert_eq!(selected.serial, "ZX1A123456");
    }

    #[test]
    fn rejects_adb_devices_for_fastboot_identity() {
        let device = DetectedDevice {
            serial: "ZX1A123456".to_owned(),
            transport: Transport::Adb,
            adb_state: Some(AdbState::Device),
            details: Vec::new(),
        };
        assert_eq!(
            select_fastboot_device(&device),
            Err(ToolError::InvalidDeviceTransport)
        );
    }

    #[test]
    fn parses_fastboot_getvar_from_stdout_or_stderr_formats() {
        assert_eq!(
            parse_fastboot_getvar("product: blackjack_64\n", "product"),
            Some("blackjack_64".to_owned())
        );
        assert_eq!(
            parse_fastboot_getvar("(bootloader) unlocked: no\r\n", "unlocked"),
            Some("no".to_owned())
        );
        assert_eq!(parse_fastboot_getvar("product: x", "unlocked"), None);
        assert_eq!(parse_fastboot_getvar("unlocked: ", "unlocked"), None);
    }

    #[test]
    fn accepts_empty_fastboot_output() {
        assert!(parse_fastboot_devices("").expect("empty output").is_empty());
    }
}
