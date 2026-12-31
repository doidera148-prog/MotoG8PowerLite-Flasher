# Architecture

## Initial technical direction

The planned desktop application uses a Rust core, Tauri 2 as the desktop boundary, and a lightweight HTML/CSS/JavaScript frontend. The frontend is a presentation layer only: device discovery, validation, firmware parsing, and process execution belong in Rust.

This is an initial direction, not a claim that a complete application scaffold or device compatibility has already been implemented.

## Components

### Device

Responsible for enumerating attached devices and collecting read-only identity data. The model must preserve raw observations separately from normalized fields so that parsing does not discard evidence.

### Transport

Owns ADB/Fastboot executable discovery and process execution. It exposes narrow typed methods, not a generic “run command” API. It enforces timeouts, output limits, cancellation, and platform-specific executable paths.

### Firmware

Inspects supported archive/container formats without executing embedded scripts. Produces a manifest of files, sizes, and hashes. Parsing must be bounded to defend against malformed or oversized packages.

### Compatibility

Evaluates explicit rules against device identity and firmware metadata. Unknown fields, unknown variants, and ambiguous matches produce an unsupported result. Compatibility rules must be traceable to documented sources.

### Operation

Models each workflow as a state machine. The first workflows are read-only: discover, identify, inspect package, and report. State transitions must be explicit and testable.

### Safety

Centralizes fail-closed preconditions. The UI cannot bypass this module. Destructive operations are not part of the initial implementation.

### Logging

Emits structured, redacted events suitable for troubleshooting. Logs should make it possible to understand what was detected and why a package was accepted or rejected without exposing secrets.

## Data flow

1. The UI requests a read-only action through a narrowly scoped Tauri command.
2. Rust validates the request and delegates to a domain service.
3. Transport or firmware code performs bounded work.
4. Compatibility and safety logic evaluate the result.
5. Rust returns a typed result; the UI renders it.
6. Structured logs record the operation and its outcome.

The frontend must never decide firmware compatibility on its own.

## Error model

Errors should distinguish at least:

- Tool not installed or not discoverable.
- No device detected.
- Multiple devices detected.
- Unsupported transport state.
- Identity incomplete or ambiguous.
- Unsupported firmware format.
- Malformed or unsafe archive.
- Firmware/device mismatch.
- Timeout or cancellation.
- Internal error.

Do not convert unknown errors into success or “compatible”.

## Platform considerations

Windows and Linux are intended targets. ADB/Fastboot availability and device access differ by platform; Linux may require udev rules and Windows may require an appropriate USB driver. These prerequisites must be documented and verified rather than silently modified by the application.

## Implementation sequence

1. Establish repository metadata and CI.
2. Add a minimal Tauri/Rust scaffold.
3. Implement typed, read-only ADB/Fastboot discovery with mocked transport tests.
4. Add device identity parsing and fixture coverage.
5. Add safe firmware package inspection.
6. Add source-backed compatibility rules for verified variants.
7. Reassess whether any write operation can be safely supported.

## Implemented read-only identity collection

The Rust library exposes `select_adb_device(&DetectedDevice)` and `read_device_identity(&SelectedAdbDevice)`. The selection step accepts only ADB transport entries in the normal `device` state and validates the serial before creating a selected-device value. Fastboot, unauthorized, offline, recovery, sideload, bootloader, and unknown states are rejected.

The selected-device type keeps its serial private, so the identity API no longer accepts an arbitrary serial string. The selection API expects a result from device discovery; because `DetectedDevice` is a public data type, this is an API-level validation boundary rather than cryptographic proof that the record came from a live discovery call.

Identity collection queries a fixed allowlist of Android properties through individual argument-vector invocations of `adb -s <serial> shell getprop <property>`. The caller cannot supply a property name or arbitrary command. The allowlist covers product/model/manufacturer/board identifiers, reported hardware SKU, build fingerprint and Android version/security patch, bootloader version, and OS-reported boot lock properties.

Each observation preserves its property name and trimmed value. Empty values remain empty and are not converted into compatibility decisions. Collection stops and returns a typed tool error if an invocation fails or times out. The operation is diagnostic-only and does not reboot or modify the handset. Device serials should not be included in public logs or documentation.
