# MotoG8PowerLite-Flasher

Desktop utility for inspecting and preparing supported Motorola Moto G8 Power Lite devices for firmware maintenance.

> **Status: early development — diagnostic-only.** This project does not currently flash firmware, unlock bootloaders, erase partitions, or claim compatibility with any device variant.

## Goals

- Detect connected devices through ADB and Fastboot.
- Collect device identity and bootloader state using read-only operations.
- Inspect firmware package structure and metadata without executing package contents.
- Verify device/firmware compatibility before any future write operation is considered.
- Provide an auditable operation log and explicit safety gates.
- Support Windows and Linux where the required platform tools and drivers are available.

## Safety policy

Flashing firmware can permanently damage a device or erase user data. The commercial name “Moto G8 Power Lite” is not sufficient to establish compatibility. The tool must identify the exact model/variant and verify the applicable firmware channel, region, bootloader state, partition layout, and documented flashing procedure.

Until these requirements are backed by reliable device-specific documentation and tests:

- Only read-only diagnostics and package inspection are in scope.
- Bootloader unlocking and all partition-writing operations remain disabled.
- The application must never accept arbitrary shell commands from the UI.
- ADB/Fastboot arguments must be constructed from typed, validated operations.
- CI tests must use mocks/fixtures and must never write to a physical device.
- Firmware binaries and proprietary images must not be committed to this repository.

See [Safety policy](docs/SAFETY.md) and [Architecture](docs/ARCHITECTURE.md).

## Planned architecture

The initial implementation is planned as a Rust core with a Tauri 2 desktop shell and a small HTML/CSS/JavaScript frontend.

- `device`: device discovery and identity.
- `transport`: narrowly scoped ADB/Fastboot process execution.
- `firmware`: archive inspection, metadata parsing, and hashing.
- `compatibility`: explicit device/firmware compatibility rules.
- `operation`: operation state machine and cancellation.
- `safety`: preflight checks and destructive-operation gates.
- `logging`: structured, redacted audit logs.

The frontend is a presentation layer. It must not construct or execute device commands.

## Motorola Software Fix reference

Motorola/Lenovo's official Software Fix documentation describes a Windows application for device diagnosis and software reinstallation. Its documented phone-rescue path uses Fastboot; it also mentions a powered-off rescue path with manual firmware selection. The documentation does not disclose the low-level transport used by that powered-off path and does not establish that XT2055-2 is supported by it.

This project uses the official workflow as a behavioral and safety reference, not as permission to reverse-engineer private services, bypass authentication, or assume that a MediaTek BROM/Preloader path is supported. Device-specific support and any authorized transport must be established independently before write capability is considered.

Reference: [Lenovo/Motorola Software Fix instructions](https://support.lenovo.com/br/pt/solutions/ht102605).

## Development status

1. [x] Repository initialized.
2. [ ] Confirm exact hardware identity and variants supported by this project.
3. [ ] Document authoritative device-specific firmware and bootloader procedures.
4. [x] Implement read-only ADB/Fastboot detection.
5. [x] Add fixture-based tests and CI.
6. [ ] Implement firmware package inspection and compatibility validation.
7. [ ] Reassess whether any write operation can be safely supported.

The read-only detection, fixture tests, formatting check, test suite, and Clippy checks passed on Linux and Windows in [CI run 21](https://github.com/doidera148-prog/MotoG8PowerLite-Flasher/actions/runs/52983959067). This validates the software checks, not hardware compatibility or flashing capability.

## Requirements

- Rust toolchain (stable).
- Node.js only if required by the selected Tauri frontend tooling.
- ADB and Fastboot platform tools for device diagnostics.
- Windows or Linux for the planned desktop targets.

## Disclaimer

This is an independent community project and is not affiliated with or endorsed by Motorola or Lenovo. Use at your own risk. Do not use this tool to flash a package unless its compatibility with the exact device variant has been independently established.
