# MotoG8PowerLite-Flasher

Desktop utility for inspecting and preparing supported Motorola Moto G8 Power Lite devices for firmware maintenance.

> **Status: early development — diagnostic-only.** This project does not currently flash firmware, unlock bootloaders, erase partitions, or claim compatibility with any device variant.

## Goals

- Detect connected devices through ADB and Fastboot for read-only diagnostics.
- Prepare a separate, fail-closed MediaTek BootROM/Preloader transport investigation for the XT2055-2; no DA/authentication handshake or write operation is currently implemented.
- Collect device identity and bootloader state using read-only operations.
- Inspect firmware package structure and metadata without executing package contents.
- Generate a compact local report of Scatter partitions and referenced images without uploading the firmware ZIP.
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

See [Safety policy](docs/SAFETY.md), [Architecture](docs/ARCHITECTURE.md), and [Motorola official recovery boundary](docs/MOTOROLA_OFFICIAL_FLOW.md). The active MediaTek integration requirements and current NOT APPROVED decision are tracked in [MediaTek integration approval gate](docs/MEDIATEK_INTEGRATION_GATE.md).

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

The current `firmware-inspect` CLI is a read-only bridge for validating local firmware archives while the Tauri interface is still being developed. It accepts one ZIP path and reports SHA-256, ZIP metadata, Scatter partition references, and exact image-name matches. It does not extract payloads or verify every ZIP entry CRC. The desktop UI exposes an explicit full-payload verification pass for CRC-32 and expanded-size checks.

## Desktop application (Tauri 2)

A first graphical shell is available in `src-tauri/` with a small Vite frontend in `web/`. It currently exposes read-only workflows:

- Discover ADB and Fastboot devices without displaying serial numbers.
- Passively enumerate MediaTek USB VID/PID and interface descriptors; identify `0E8D:2000` as Preloader from AOSP mapping and `0E8D:0003` provisionally as BROM from two device-specific XT2055-2 / MT6765 community reports. Other IDs remain ambiguous.
- Select a local firmware ZIP through the native desktop file dialog, or enter its path manually.
- Inspect a local ZIP and show its SHA-256, archive inventory, and Scatter summary.
- Explicitly inspect the allowlisted `userdata.img`, `system.img`, and `system_other.img` Sparse streams without extracting them; archive sizes, entry counts, compression ratios, and entry names are bounded.
- Optionally verify every non-directory ZIP payload in a separate streaming pass, checking CRC-32 and declared expanded sizes without extracting files. This can take several minutes for multi-gigabyte packages and does not authenticate Motorola firmware.

The UI does not invoke a generic shell, accept device commands, extract firmware, upload files, or expose flashing controls. Firmware authenticity is always reported as unverified, and write operations remain disabled.

### Device/firmware preflight (read-only)

The graphical shell also provides a **Compatibilidade do dispositivo** preflight. It prefers exactly one connected ADB device in the authorized `device` state and reads only the six fixed identity properties required by the comparison. If no ADB device is present, it falls back to exactly one Fastboot device and reads only `product` and `unlocked`; this path can perform partial checks but always reports the result as incomplete because Fastboot does not establish the XT2055-2 hardware SKU. For this device, Fastboot is diagnostic-only and is not the firmware recovery writer; the intended low-level investigation is a separate MediaTek BootROM/Preloader path. Multiple devices on the selected transport, unauthorized ADB, or identity-read failures stop the workflow rather than selecting a device arbitrarily. Device serials are not displayed.

The result distinguishes metadata matches, mismatches, unknown values, warnings, and informational observations. A result of “Metadados consistentes” from ADB is only a comparison of OS-reported identity and untrusted package metadata; a Fastboot-only result remains incomplete. Neither result proves Motorola authenticity, service authorization, regional/channel eligibility, partition-write safety, or support for a particular recovery transport. The UI explicitly reports authenticity as unverified and keeps all write operations disabled. No Motorola authentication request is performed.

### Linux development

Install the Tauri 2 Linux prerequisites (WebKitGTK, GTK, and the build tools) according to the [Tauri Linux prerequisites](https://v2.tauri.app/start/prerequisites/#linux). Install Node.js/npm and Rust, then run:

```bash
npm install
npm run build
cargo tauri dev --config src-tauri/tauri.conf.json
```

Install the Tauri CLI with `cargo install tauri-cli --version "^2"` if `cargo tauri` is unavailable. The GUI is an early scaffold; it must pass CI and local desktop validation before being treated as a release build.

## Motorola Software Fix reference

Motorola/Lenovo's official Software Fix documentation describes a Windows application for device diagnosis and software reinstallation. Its documented phone-rescue path uses Fastboot; it also mentions a powered-off rescue path with manual firmware selection. The documentation does not disclose the low-level transport used by that powered-off path and does not establish that XT2055-2 is supported by it.

Motorola's first-party RSD/LMST troubleshooting portal explicitly documents `Connect BROM failed: STATUS_BROM_CMD_STARTCMD_FAIL` and `Preloader COM port not found` in phone flashing diagnostics. This confirms that BROM/Preloader communication belongs to Motorola's official MTK service tooling; it is not merely a third-party technique. The maintainer confirms that XT2055-2 recovery is not performed through ordinary Fastboot. Fastboot remains read-only diagnostics, while the recovery architecture must target the official-authorized MediaTek BROM path. The public portal does not publish the complete DA/authentication protocol or a per-model XT2055-2 recipe. No BROM/DA/authentication handshake or write operation is implemented.

References: [Lenovo/Motorola Software Fix instructions](https://support.lenovo.com/br/pt/solutions/ht102605) · [Motorola RSD official LMST troubleshooting portal (BROM/Preloader)](https://rsd.motorola.com/cs/servlets/guides?action=viewAllGuides).

## Development status

1. [x] Repository initialized.
2. [ ] Confirm exact hardware identity and variants supported by this project.
3. [ ] Document authoritative device-specific firmware and bootloader procedures.
4. [x] Implement read-only ADB/Fastboot detection.
5. [x] Add fixture-based tests and CI.
6. [x] Implement bounded, read-only ZIP inspection, SHA-256 identity, Flashfile XML metadata parsing, and MediaTek Scatter inventory.
7. [ ] Validate firmware authenticity and device/package compatibility using authoritative Motorola evidence.
8. [ ] Reassess whether any authorized write operation can be safely supported.

The read-only detection, fixture tests, formatting check, test suite, and Clippy checks passed on Linux and Windows in [CI run 21](https://github.com/doidera148-prog/MotoG8PowerLite-Flasher/actions/runs/52983959067). This validates the software checks, not hardware compatibility or flashing capability.

## Local firmware inventory (read-only)

With Rust installed, run the inspector against the ZIP on your computer:

```bash
cargo run --bin firmware-inspect -- "/path/to/firmware.zip"
```

For the XT2055-2 package discussed during development:

```bash
cargo run --bin firmware-inspect -- "$HOME/Downloads/QODS30.163_7_32_2202_220323_user_SIGN_011_SVC1.zip"
```

The report is small and includes the archive SHA-256, Scatter platform/project/storage, partition count, and whether each downloadable image filename exactly matches an entry in the ZIP. Share the report text instead of uploading the multi-gigabyte archive. The command only reads the local ZIP: it does not extract files, execute `flash_all.bat`, verify Motorola authenticity, contact the phone, or flash anything. ZIP payload CRC verification is not part of this quick inventory.

## Requirements

- Rust toolchain (stable).
- Node.js only if required by the selected Tauri frontend tooling.
- ADB and Fastboot platform tools for device diagnostics.
- Windows or Linux for the planned desktop targets.

## Disclaimer

This is an independent community project and is not affiliated with or endorsed by Motorola or Lenovo. Use at your own risk. Do not use this tool to flash a package unless its compatibility with the exact device variant has been independently established.


### Passive MediaTek USB observation history

The GUI retains up to 10 manual MediaTek USB snapshot summaries in memory. An additional, explicitly started 12-second observer samples USB descriptors with a 20 ms sleep target between enumerations (actual cadence also includes USB enumeration time) and records VID/PID connect/disconnect transitions with monotonic elapsed time. It reuses one libusb context, never opens devices, claims interfaces, reads serial strings, sends transfers, or persists the timeline. Shorter-than-sample-window BROM appearances may still be missed; an observed `0E8D:0003` remains a BROM candidate, not a protocol-session confirmation. Descriptor failures with no confirmed device are reported as inconclusive rather than as confirmed device absence.


The passive MediaTek observer exposes three explicit snapshot states: `not_detected` (enumeration completed without a visible MediaTek VID), `devices_observed` (at least one MediaTek descriptor was readable, even if another read warned), and `inconclusive` (no MediaTek device was confirmed because descriptor enumeration had failures). These are observations only, not proof of hardware absence or BROM authentication.


### Local MediaTek integration evidence report

The desktop UI displays the eight approval gates from [docs/MEDIATEK_INTEGRATION_GATE.md](docs/MEDIATEK_INTEGRATION_GATE.md) as a local, static evidence snapshot. Each item is labeled partial, pending, or blocked with its current documented basis. This is not an online Motorola check, device attestation, DA validation, or authorization. The decision remains **NOT APPROVED** for active transport; no BROM handshake, DA transfer, authentication exchange, memory access, or write operation is enabled.


The integration evidence snapshot can be exported from the GUI as a versioned JSON file. It contains only the static gate statuses, their documented basis, limitations, generation timestamp, and privacy declarations. It deliberately excludes device identifiers, local paths, credentials, tokens, and firmware contents. The export is not a vendor authorization or live device attestation.


The evidence JSON schema is covered by Node's built-in test runner (`npm test`). The desktop CI runs these privacy/fail-closed checks on both Linux and Windows before building the frontend.


The timeline transition detector preserves a previously observed BROM candidate across intermediate empty USB samples. This prevents a disconnect gap from hiding a later Preloader PID observation. The transition remains descriptor-level evidence only; neither stage is promoted to a protocol session.
