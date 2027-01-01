//! Read-only MediaTek Preloader identification adapted from public protocol references.
//!
//! Protocol reference: R0rt1z2/moto-experiments (MIT), src/device.py and
//! src/commands.py; cross-checked against bkerler/mtkclient (GPL-3.0),
//! mtkclient/Library/Port.py.
//!
//! This module intentionally implements only the Preloader handshake,
//! GET_HW_CODE (0xFD), and GET_HW_SW_VER (0xFC). It does not query
//! MEID/SOC-ID, upload or jump to a DA,
//! access arbitrary memory, negotiate authentication, or write device storage.

use serde::Serialize;
use serialport::{SerialPort, SerialPortType};
use std::time::{Duration, Instant};

const MEDIATEK_VID: u16 = 0x0e8d;
const PRELOADER_PID: u16 = 0x2000;
const PRELOADER_BAUD: u32 = 115_200;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_millis(350);
const HANDSHAKE_STEP_TIMEOUT: Duration = Duration::from_millis(150);
const IO_TIMEOUT: Duration = Duration::from_millis(80);
const CMD_GET_HW_SW_VER: u8 = 0xfc;
const CMD_GET_HW_CODE: u8 = 0xfd;
const EXPECTED_MT6765_HW_CODE: u16 = 0x0766;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreloaderIdentity {
    pub hw_code: u16,
    pub hw_sub_code: u16,
    pub hw_version: u16,
    pub sw_version: u16,
    pub matches_mt6765: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreloaderProbeStatus {
    EnumerationFailed,
    NoCandidatePorts,
    Identified,
    PortOpenFailed,
    HandshakeFailed,
    HandshakeRejected,
    ProtocolTimeout,
    ProtocolFailed,
    IoFailed,
    MixedResults,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreloaderProbeReport {
    pub status: PreloaderProbeStatus,
    pub candidate_ports: usize,
    pub identified_devices: Vec<PreloaderIdentity>,
    pub port_open_failures: usize,
    pub handshake_failures: usize,
    pub handshake_rejections: usize,
    pub protocol_timeouts: usize,
    pub protocol_failures: usize,
    pub io_failures: usize,
    pub warnings: Vec<String>,
}

/// Find MediaTek Preloader serial ports and perform only the read-only
/// synchronization + hardware-code query used by the referenced projects.
///
/// A VID/PID match is treated only as a candidate. A successful handshake and
/// valid GET_HW_CODE response are required before returning an identity.
pub fn identify_preloader_devices() -> PreloaderProbeReport {
    let ports = match serialport::available_ports() {
        Ok(ports) => ports,
        Err(_) => {
            return PreloaderProbeReport {
                status: PreloaderProbeStatus::EnumerationFailed,
                candidate_ports: 0,
                identified_devices: Vec::new(),
                port_open_failures: 0,
                handshake_failures: 0,
                handshake_rejections: 0,
                protocol_timeouts: 0,
                protocol_failures: 0,
                io_failures: 0,
                warnings: vec!["Não foi possível enumerar portas seriais USB.".to_owned()],
            };
        }
    };

    let candidates: Vec<_> = ports
        .into_iter()
        .filter(|port| {
            matches!(
                &port.port_type,
                SerialPortType::UsbPort(info)
                    if is_supported_preloader_serial_id(info.vid, info.pid)
            )
        })
        .collect();

    let candidate_ports = candidates.len();
    let mut identified_devices = Vec::new();
    let mut warnings = Vec::new();
    let mut port_open_failures = 0;
    let mut handshake_failures = 0;
    let mut handshake_rejections = 0;
    let mut protocol_timeouts = 0;
    let mut protocol_failures = 0;
    let mut io_failures = 0;

    for candidate in candidates {
        match probe_port(&candidate.port_name) {
            Ok(identity) => identified_devices.push(identity),
            Err(ProbeError::Open) => {
                port_open_failures += 1;
                warnings.push(
                    "Uma porta Preloader candidata não pôde ser aberta; verifique permissões e se outro programa a está utilizando."
                        .to_owned(),
                );
            }
            Err(ProbeError::HandshakeTimeout) => {
                handshake_failures += 1;
                warnings.push(
                    "Uma porta Preloader candidata não respondeu ao handshake protocolar."
                        .to_owned(),
                );
            }
            Err(ProbeError::HandshakeRejected) => {
                handshake_rejections += 1;
                warnings.push(
                    "A porta respondeu ao handshake, mas rejeitou a sequência de bytes esperada."
                        .to_owned(),
                );
            }
            Err(ProbeError::ProtocolTimeout) => {
                protocol_timeouts += 1;
                warnings.push(
                    "O Preloader aceitou o handshake, mas não concluiu a resposta aos comandos de identificação dentro do prazo."
                        .to_owned(),
                );
            }
            Err(ProbeError::Protocol) => {
                protocol_failures += 1;
                warnings.push(
                    "Uma porta respondeu, mas a resposta de identificação Preloader foi inválida."
                        .to_owned(),
                );
            }
            Err(ProbeError::Io) => {
                io_failures += 1;
                warnings.push(
                    "A comunicação serial foi interrompida por uma falha de I/O; isso não confirma rejeição do protocolo."
                        .to_owned(),
                );
            }
        }
    }

    let status = classify_probe_status(
        candidate_ports,
        !identified_devices.is_empty(),
        &ProbeFailureCounts {
            port_open: port_open_failures,
            handshake_timeout: handshake_failures,
            handshake_rejected: handshake_rejections,
            protocol_timeout: protocol_timeouts,
            protocol: protocol_failures,
            io: io_failures,
        },
    );

    PreloaderProbeReport {
        status,
        candidate_ports,
        identified_devices,
        port_open_failures,
        handshake_failures,
        handshake_rejections,
        protocol_timeouts,
        protocol_failures,
        io_failures,
        warnings,
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct ProbeFailureCounts {
    port_open: usize,
    handshake_timeout: usize,
    handshake_rejected: usize,
    protocol_timeout: usize,
    protocol: usize,
    io: usize,
}

fn classify_probe_status(
    candidate_ports: usize,
    has_identified_device: bool,
    failures: &ProbeFailureCounts,
) -> PreloaderProbeStatus {
    if candidate_ports == 0 {
        return PreloaderProbeStatus::NoCandidatePorts;
    }

    let failure_kinds = usize::from(failures.port_open > 0)
        + usize::from(failures.handshake_timeout > 0)
        + usize::from(failures.handshake_rejected > 0)
        + usize::from(failures.protocol_timeout > 0)
        + usize::from(failures.protocol > 0)
        + usize::from(failures.io > 0);
    if failure_kinds > 1 || (has_identified_device && failure_kinds > 0) {
        PreloaderProbeStatus::MixedResults
    } else if has_identified_device {
        PreloaderProbeStatus::Identified
    } else if failures.port_open > 0 {
        PreloaderProbeStatus::PortOpenFailed
    } else if failures.handshake_timeout > 0 {
        PreloaderProbeStatus::HandshakeFailed
    } else if failures.handshake_rejected > 0 {
        PreloaderProbeStatus::HandshakeRejected
    } else if failures.protocol_timeout > 0 {
        PreloaderProbeStatus::ProtocolTimeout
    } else if failures.protocol > 0 {
        PreloaderProbeStatus::ProtocolFailed
    } else {
        PreloaderProbeStatus::IoFailed
    }
}

/// Restrict the serial protocol probe to the exact USB ID whose
/// Preloader serial behavior is covered by the current implementation.
/// Other MTKClient IDs remain passive USB candidates; some use raw USB
/// interfaces rather than a serial endpoint and must not be probed here.
fn is_supported_preloader_serial_id(vendor_id: u16, product_id: u16) -> bool {
    vendor_id == MEDIATEK_VID && product_id == PRELOADER_PID
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProbeError {
    Open,
    HandshakeTimeout,
    HandshakeRejected,
    ProtocolTimeout,
    Protocol,
    Io,
}

fn classify_io_error(
    error: std::io::Error,
    timeout: ProbeError,
    rejected: ProbeError,
) -> ProbeError {
    match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => timeout,
        std::io::ErrorKind::InvalidData => rejected,
        _ => ProbeError::Io,
    }
}

fn probe_port(port_name: &str) -> Result<PreloaderIdentity, ProbeError> {
    let mut port = serialport::new(port_name, PRELOADER_BAUD)
        .timeout(IO_TIMEOUT)
        .open()
        .map_err(|_| ProbeError::Open)?;

    perform_handshake(&mut *port).map_err(|error| {
        classify_io_error(
            error,
            ProbeError::HandshakeTimeout,
            ProbeError::HandshakeRejected,
        )
    })?;
    let hw_code = query_hw_code(&mut *port).map_err(|error| {
        classify_io_error(error, ProbeError::ProtocolTimeout, ProbeError::Protocol)
    })?;
    let (hw_sub_code, hw_version, sw_version) =
        query_hw_sw_version(&mut *port).map_err(|error| {
            classify_io_error(error, ProbeError::ProtocolTimeout, ProbeError::Protocol)
        })?;

    Ok(PreloaderIdentity {
        hw_code,
        hw_sub_code,
        hw_version,
        sw_version,
        matches_mt6765: hw_code == EXPECTED_MT6765_HW_CODE,
    })
}

fn perform_handshake(port: &mut dyn SerialPort) -> std::io::Result<()> {
    let deadline = Instant::now() + HANDSHAKE_TIMEOUT;

    loop {
        port.write_all(&[0xa0])?;
        let mut response = [0_u8; 1];

        match port.read_exact(&mut response) {
            Ok(()) if response[0] == 0x5f => break,
            Ok(()) => {
                let _ = port.clear(serialport::ClearBuffer::Input);
            }
            Err(error) if error.kind() == std::io::ErrorKind::TimedOut => {}
            Err(error) => return Err(error),
        }

        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "Preloader handshake timed out",
            ));
        }
    }

    for byte in [0x0a_u8, 0x50, 0x05] {
        port.write_all(&[byte])?;
        let mut response = [0_u8; 1];
        read_exact_with_deadline(port, &mut response, HANDSHAKE_STEP_TIMEOUT)?;
        if response[0] != !byte {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "Preloader handshake echo mismatch",
            ));
        }
    }

    Ok(())
}

fn query_hw_code(port: &mut dyn SerialPort) -> Result<u16, std::io::Error> {
    port.write_all(&[CMD_GET_HW_CODE])?;

    // The reference implementation consumes the command echo before the
    // two-byte HW code and two-byte status fields.
    let mut echo = [0_u8; 1];
    read_exact_with_deadline(port, &mut echo, Duration::from_millis(500))?;
    if echo[0] != CMD_GET_HW_CODE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Preloader command echo mismatch",
        ));
    }

    let mut response = [0_u8; 4];
    read_exact_with_deadline(port, &mut response, Duration::from_millis(500))?;
    parse_hw_code_response(echo[0], &response)
}

fn parse_hw_code_response(command_echo: u8, response: &[u8; 4]) -> Result<u16, std::io::Error> {
    if command_echo != CMD_GET_HW_CODE {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Preloader command echo mismatch",
        ));
    }

    let hw_code = u16::from_le_bytes([response[0], response[1]]);
    let status = u16::from_le_bytes([response[2], response[3]]);
    if status != 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Preloader returned a non-zero status",
        ));
    }

    Ok(hw_code)
}

fn query_hw_sw_version(port: &mut dyn SerialPort) -> Result<(u16, u16, u16), std::io::Error> {
    port.write_all(&[CMD_GET_HW_SW_VER])?;

    let mut response = [0_u8; 9];
    read_exact_with_deadline(port, &mut response, Duration::from_millis(700))?;

    if response[0] != CMD_GET_HW_SW_VER {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Preloader HW/SW version command echo mismatch",
        ));
    }

    parse_hw_sw_version_response(&response)
}

fn parse_hw_sw_version_response(response: &[u8; 9]) -> Result<(u16, u16, u16), std::io::Error> {
    if response[0] != CMD_GET_HW_SW_VER {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Preloader HW/SW version command echo mismatch",
        ));
    }

    let hw_sub_code = u16::from_le_bytes([response[1], response[2]]);
    let hw_version = u16::from_le_bytes([response[3], response[4]]);
    let sw_version = u16::from_le_bytes([response[5], response[6]]);
    let status = u16::from_le_bytes([response[7], response[8]]);

    if status != 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Preloader HW/SW version returned a non-zero status",
        ));
    }

    Ok((hw_sub_code, hw_version, sw_version))
}

/// Read the requested byte count while tolerating short timeout gaps, as the
/// upstream serial transport does. A single overall deadline bounds the probe.
fn read_exact_with_deadline<R: std::io::Read + ?Sized>(
    port: &mut R,
    buffer: &mut [u8],
    timeout: Duration,
) -> Result<(), std::io::Error> {
    let deadline = Instant::now() + timeout;
    let mut offset = 0;

    while offset < buffer.len() {
        if Instant::now() >= deadline {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "Preloader response timed out",
            ));
        }

        match port.read(&mut buffer[offset..]) {
            Ok(0) => std::thread::sleep(Duration::from_millis(1)),
            Ok(count) => offset += count,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(error) => return Err(error),
        }
    }

    if Instant::now() > deadline {
        return Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "Preloader response timed out",
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        classify_io_error, classify_probe_status, is_supported_preloader_serial_id,
        parse_hw_code_response, parse_hw_sw_version_response, PreloaderProbeStatus, ProbeError,
        ProbeFailureCounts, CMD_GET_HW_CODE, EXPECTED_MT6765_HW_CODE, MEDIATEK_VID, PRELOADER_PID,
    };

    #[test]
    fn probe_status_distinguishes_enumeration_outcomes() {
        assert_eq!(
            classify_probe_status(0, false, &ProbeFailureCounts::default()),
            PreloaderProbeStatus::NoCandidatePorts
        );
        assert_eq!(
            classify_probe_status(
                1,
                false,
                &ProbeFailureCounts {
                    port_open: 1,
                    ..Default::default()
                }
            ),
            PreloaderProbeStatus::PortOpenFailed
        );
        assert_eq!(
            classify_probe_status(
                1,
                false,
                &ProbeFailureCounts {
                    handshake_timeout: 1,
                    ..Default::default()
                }
            ),
            PreloaderProbeStatus::HandshakeFailed
        );
        assert_eq!(
            classify_probe_status(
                1,
                false,
                &ProbeFailureCounts {
                    protocol: 1,
                    ..Default::default()
                }
            ),
            PreloaderProbeStatus::ProtocolFailed
        );
        assert_eq!(
            classify_probe_status(
                1,
                false,
                &ProbeFailureCounts {
                    protocol_timeout: 1,
                    ..Default::default()
                }
            ),
            PreloaderProbeStatus::ProtocolTimeout
        );
        assert_eq!(
            classify_probe_status(
                1,
                false,
                &ProbeFailureCounts {
                    handshake_rejected: 1,
                    ..Default::default()
                }
            ),
            PreloaderProbeStatus::HandshakeRejected
        );
        assert_eq!(
            classify_io_error(
                std::io::Error::from(std::io::ErrorKind::TimedOut),
                ProbeError::HandshakeTimeout,
                ProbeError::HandshakeRejected,
            ),
            ProbeError::HandshakeTimeout
        );
        assert_eq!(
            classify_io_error(
                std::io::Error::from(std::io::ErrorKind::InvalidData),
                ProbeError::HandshakeTimeout,
                ProbeError::HandshakeRejected,
            ),
            ProbeError::HandshakeRejected
        );
        assert_eq!(
            classify_io_error(
                std::io::Error::from(std::io::ErrorKind::BrokenPipe),
                ProbeError::HandshakeTimeout,
                ProbeError::HandshakeRejected,
            ),
            ProbeError::Io
        );
        assert_eq!(
            classify_probe_status(
                1,
                false,
                &ProbeFailureCounts {
                    io: 1,
                    ..Default::default()
                }
            ),
            PreloaderProbeStatus::IoFailed
        );
        assert_eq!(
            classify_probe_status(1, true, &ProbeFailureCounts::default()),
            PreloaderProbeStatus::Identified
        );
        assert_eq!(
            classify_probe_status(
                2,
                true,
                &ProbeFailureCounts {
                    port_open: 1,
                    ..Default::default()
                }
            ),
            PreloaderProbeStatus::MixedResults
        );
        assert_eq!(
            classify_probe_status(
                2,
                false,
                &ProbeFailureCounts {
                    port_open: 1,
                    handshake_timeout: 1,
                    ..Default::default()
                }
            ),
            PreloaderProbeStatus::MixedResults
        );
    }

    #[test]
    fn target_preloader_usb_ids_are_scoped_to_mediatek() {
        assert_eq!(MEDIATEK_VID, 0x0e8d);
        assert_eq!(PRELOADER_PID, 0x2000);
    }

    #[test]
    fn serial_probe_is_limited_to_the_verified_preloader_usb_id() {
        assert!(is_supported_preloader_serial_id(0x0e8d, 0x2000));
        for product_id in [0x0003, 0x2001, 0x201d, 0x20ff, 0x3000, 0x6000] {
            assert!(!is_supported_preloader_serial_id(0x0e8d, product_id));
        }
        assert!(!is_supported_preloader_serial_id(0x1234, 0x2000));
    }

    #[test]
    fn parses_hw_code_response_and_rejects_invalid_status_or_echo() {
        let response = [0x66, 0x07, 0x00, 0x00];
        assert_eq!(
            parse_hw_code_response(CMD_GET_HW_CODE, &response).expect("valid HWCODE response"),
            0x0766
        );
        assert!(parse_hw_code_response(0x00, &response).is_err());
        assert!(parse_hw_code_response(CMD_GET_HW_CODE, &[0x66, 0x07, 0x01, 0x00]).is_err());
    }

    #[test]
    fn parses_hw_sw_version_response_little_endian() {
        let response = [0xfc, 0x34, 0x12, 0x78, 0x56, 0xbc, 0x9a, 0x00, 0x00];
        assert_eq!(
            parse_hw_sw_version_response(&response).expect("valid version response"),
            (0x1234, 0x5678, 0x9abc)
        );
    }

    #[test]
    fn rejects_nonzero_hw_sw_status() {
        let response = [0xfc, 0, 0, 0, 0, 0, 0, 1, 0];
        assert!(parse_hw_sw_version_response(&response).is_err());
    }

    struct ChunkedReader<R> {
        inner: R,
        max_chunk: usize,
    }

    impl<R: std::io::Read> std::io::Read for ChunkedReader<R> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let limit = buffer.len().min(self.max_chunk);
            self.inner.read(&mut buffer[..limit])
        }
    }

    struct EmptyReader;

    impl std::io::Read for EmptyReader {
        fn read(&mut self, _buffer: &mut [u8]) -> std::io::Result<usize> {
            Ok(0)
        }
    }

    #[test]
    fn read_exact_with_deadline_accumulates_partial_reads() {
        let source = std::io::Cursor::new(vec![0x10, 0x20, 0x30, 0x40]);
        let mut reader = ChunkedReader {
            inner: source,
            max_chunk: 1,
        };
        let mut response = [0_u8; 4];

        super::read_exact_with_deadline(
            &mut reader,
            &mut response,
            std::time::Duration::from_millis(50),
        )
        .expect("partial reads should be accumulated");

        assert_eq!(response, [0x10, 0x20, 0x30, 0x40]);
    }

    struct InterruptedOnceReader {
        interrupted: bool,
    }

    impl std::io::Read for InterruptedOnceReader {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if !self.interrupted {
                self.interrupted = true;
                return Err(std::io::Error::from(std::io::ErrorKind::Interrupted));
            }
            if buffer.is_empty() {
                return Ok(0);
            }
            buffer[0] = 0x7b;
            Ok(1)
        }
    }

    #[test]
    fn read_exact_with_deadline_retries_interrupted_reads() {
        let mut reader = InterruptedOnceReader { interrupted: false };
        let mut response = [0_u8; 1];
        super::read_exact_with_deadline(
            &mut reader,
            &mut response,
            std::time::Duration::from_millis(50),
        )
        .expect("interrupted reads should be retried");
        assert_eq!(response, [0x7b]);
    }

    struct DelayedReader {
        delay: std::time::Duration,
    }

    impl std::io::Read for DelayedReader {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            std::thread::sleep(self.delay);
            if buffer.is_empty() {
                return Ok(0);
            }
            buffer[0] = 0x5a;
            Ok(1)
        }
    }

    #[test]
    fn read_exact_with_deadline_rejects_data_arriving_after_deadline() {
        let mut reader = DelayedReader {
            delay: std::time::Duration::from_millis(15),
        };
        let mut response = [0_u8; 1];
        let error = super::read_exact_with_deadline(
            &mut reader,
            &mut response,
            std::time::Duration::from_millis(2),
        )
        .expect_err("data arriving after the deadline must be rejected");

        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    }

    #[test]
    fn read_exact_with_deadline_stops_after_empty_reader_timeout() {
        let mut reader = EmptyReader;
        let mut response = [0_u8; 1];
        let error = super::read_exact_with_deadline(
            &mut reader,
            &mut response,
            std::time::Duration::from_millis(5),
        )
        .expect_err("an empty reader must time out");

        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    }

    #[test]
    fn expected_hw_code_matches_mt6765() {
        assert_eq!(EXPECTED_MT6765_HW_CODE, 0x0766);
    }
}
