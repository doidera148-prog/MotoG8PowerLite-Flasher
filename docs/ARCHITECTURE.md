# Architecture

## Initial technical direction

The planned desktop application uses a Rust core, Tauri 2 as the desktop boundary, and a lightweight HTML/CSS/JavaScript frontend. The frontend is a presentation layer only: device discovery, validation, firmware parsing, and process execution belong in Rust.

This is an initial direction, not a claim that a complete application scaffold or device compatibility has already been implemented.

## Current desktop shell

The Tauri 2 shell lives in `src-tauri/`; the presentation layer is plain HTML/CSS/JavaScript under `web/`, built with Vite. Its invoke surface is limited to `discover_devices`, `identify_mediatek_preloader`, `inspect_mediatek_usb`, `observe_mediatek_usb_window`, `inspect_firmware`, `verify_firmware_payload`, `inspect_sparse_images`, `inspect_preflight`, `inspect_da_container`, and `inspect_da_artifact`. The DA-container command is an offline, bounded metadata parser only: it does not extract or execute payloads, validate cryptographic signatures, establish device compatibility, authenticate, or communicate with a handset. The MediaTek observer enumerates VID/PID and interface descriptors only; it does not open device handles, claim interfaces, read USB serial strings, or send transfers. A separately invoked, bounded 12-second observer reuses one libusb context and performs a 20 ms sleep target after each enumeration, recording only VID/PID appearance/disappearance events and elapsed monotonic time. The actual sample period is the USB enumeration duration plus that sleep target (and scheduler delay), so 20 ms is not a guaranteed sampling cadence. It is not a BROM keep-alive and cannot prevent the handset from leaving BootROM; short appearances between samples may be missed. The `0E8D:2000` pair is labeled Preloader based on the AOSP USB ID mapping. The `0E8D:0003` pair is labeled only as a BROM candidate based on device-specific community reports for XT2055-2 / MT6765; this candidate label is not a confirmed protocol stage or active session. All other MediaTek IDs remain ambiguous. This is a passive display classification only, not cryptographic device attestation or authorization. The Sparse inspector reads only three fixed image names and applies the same archive, entry-count, expanded-size, compression-ratio, and path-name bounds as the ZIP inspector. No shell plugin or filesystem plugin is enabled. The firmware path is supplied explicitly by the user and is only opened by the existing bounded ZIP inspector. Device serials are not returned to the UI.

The `inspect_preflight` command runs in a blocking worker and follows a fail-closed transport-selection sequence. It validates the user-selected path, then prefers exactly one ADB device in the normal authorized `device` state and collects the six fixed identity properties. If ADB reports no devices, it accepts exactly one Fastboot device and reads only `product` and `unlocked`; a Fastboot-only report is always incomplete because it cannot establish the XT2055-2 hardware SKU. Multiple ADB devices, unauthorized ADB, multiple Fastboot devices, identity collection failures, and package inspection failures stop the workflow rather than choosing arbitrarily. Within the preflight evaluator, a required identity property must also have exactly one non-empty observation; duplicate values are treated as ambiguous (Unknown), even when they are identical or one matches the expected value. The command returns typed check summaries without exposing the device serial.

The preflight is an assessment of observed metadata only. A metadata-consistent result must not be interpreted as Motorola package authentication, account/service authorization, region/channel eligibility, a validated flashing recipe, or proof that a transport is supported. The command performs no Motorola authentication request and does not enable any write capability.

The shell currently exposes no write, unlock, erase, format, signature-upload, or arbitrary-command operation. A future official-authentication integration must be a separate transport/service module with documented authorization semantics and exact XT2055-2 support evidence; it must not be implemented as a frontend shortcut or a generic process runner.

## Components

### Device

Responsible for enumerating attached devices and collecting read-only identity data. The model must preserve raw observations separately from normalized fields so that parsing does not discard evidence.

### Transport

Owns ADB/Fastboot executable discovery and process execution. It exposes narrow typed methods, not a generic “run command” API. It enforces timeouts, output limits, cancellation, and platform-specific executable paths.

Future service transports must be separate, explicitly authorized implementations. A MediaTek BROM/Preloader transport must not be inferred from the SoC name or USB enumeration alone, and must not attempt to bypass Secure Boot, SLA, DA authentication, or other device protections.

### Firmware

Inspects supported archive/container formats without executing embedded scripts. Produces a manifest of files, sizes, and hashes. Parsing must be bounded to defend against malformed or oversized packages.

### Compatibility

Evaluates explicit rules against device identity and firmware metadata. Unknown fields, unknown variants, and ambiguous matches produce an unsupported result. Compatibility rules must be traceable to documented sources.

### Operation

Models each workflow as a state machine. The first workflows are read-only: discover, identify, inspect package, and report. State transitions must be explicit and testable.

A future recovery workflow should separate firmware discovery/download, package verification, device preflight, transport selection, execution, and post-flash verification. No transport may be selected solely because it can communicate with the chipset.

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

The desktop CI validates the Tauri frontend/backend on both Ubuntu and Windows. Windows validation is required because the official Software Fix client is documented for Windows 10/11; it does not mean the private client is embedded, automated, or authenticated by this application. The evidence and integration boundary are recorded in [MOTOROLA_OFFICIAL_FLOW.md](MOTOROLA_OFFICIAL_FLOW.md).

Motorola's first-party RSD/LMST troubleshooting portal explicitly documents BROM connection failures and missing Preloader COM ports in MTK phone-service diagnostics. This establishes that BROM/Preloader communication exists in Motorola's official service tooling, but it does not publish the complete DA/authentication protocol or a per-SKU XT2055-2 recipe. For this project, the maintainer confirms that ordinary Fastboot is not the XT2055-2 firmware-update path; Fastboot remains diagnostic-only. The MediaTek USB observer is passive and must not infer BROM from an unknown VID/PID. Exact service eligibility and any active integration remain unverified.

The project should reproduce the official workflow's safety properties and observable stages where possible, but must not impersonate Motorola services, extract credentials, bypass authentication, or reuse proprietary components without authorization.

Reference: [Lenovo/Motorola Software Fix instructions](https://support.lenovo.com/br/pt/solutions/ht102605).

## Implementation sequence

1. Establish repository metadata and CI.
2. Add a minimal Tauri/Rust scaffold.
3. Implement typed, read-only ADB/Fastboot discovery with mocked transport tests.
4. Add device identity parsing and fixture coverage.
5. Add safe firmware package inspection.
6. Add source-backed compatibility rules for verified variants.
7. Keep the MediaTek USB observer passive; classify only source-backed VID/PID mappings, retain ambiguity for unmapped IDs, and never send USB transfers.
8. Establish exact XT2055-2 service eligibility, DA provenance, authentication semantics, and an authorized integration boundary before considering any active BROM session.
9. Reassess whether any write operation can be safely supported.

## Implemented read-only identity collection

The Rust library exposes `select_adb_device(&DetectedDevice)` and `read_device_identity(&SelectedAdbDevice)`. The selection step accepts only ADB transport entries in the normal `device` state and validates the serial before creating a selected-device value. Fastboot, unauthorized, offline, recovery, sideload, bootloader, and unknown states are rejected.

The selected-device type keeps its serial private, so the identity API no longer accepts an arbitrary serial string. The selection API expects a result from device discovery; because `DetectedDevice` is a public data type, this is an API-level validation boundary rather than cryptographic proof that the record came from a live discovery call.

Identity collection queries exactly six fixed Android properties through individual argument-vector invocations of `adb -s <serial> shell getprop <property>`: `ro.product.device`, `ro.product.manufacturer`, `ro.board.platform`, `ro.boot.hardware.sku`, `ro.boot.flash.locked`, and `ro.boot.vbmeta.device_state`. The caller cannot supply a property name or arbitrary command. Build fingerprints, radio data, serial properties, IMEI, and unrelated version metadata are deliberately excluded.

Each observation preserves its property name and trimmed value. Empty values remain empty and are not converted into compatibility decisions. Collection stops and returns a typed tool error if an invocation fails or times out. The operation is diagnostic-only and does not reboot or modify the handset. Device serials should not be included in public logs or documentation.

## Test coverage

The Rust tests include bounded-output reader behavior, rejection when output exceeds the configured limit, and assertions that identity collection builds only the fixed ADB argument sequence. These are isolated unit tests and do not invoke a physical handset. The CI workflow runs formatting, all-target/all-feature tests, and Clippy with warnings denied on Linux and Windows. A green CI run validates those software checks only; it does not prove device compatibility or authorize firmware writes.


## Official recovery workflow model

The current Lenovo/Motorola Software Fix guide describes two phone-rescue entry paths:

1. **Fastboot connection:** connect the phone in Fastboot; Software Fix attempts to match the firmware automatically. If a matching model/package is available, the user downloads it and explicitly starts Rescue.
2. **Powered-off/manual selection:** the guide says to enter the powered-off mode and select the device firmware. It does not document the USB protocol, authentication, or exact device support for this path.

The manual phone selection flow exposes product name and model name and may request additional matching parameters such as HW Code, SIM count, and target country when no ROM match is found. The app must treat these as firmware-catalog selectors, not as proof of device identity. The values must be corroborated against the connected device and authoritative package metadata.

The guide explicitly says not all features are available on all devices. Therefore a model appearing in a general product family, a third-party firmware listing, or a successful device detection must never be treated as proof that Software Fix supports rescue for XT2055-2.

The official guide is the behavioral reference for the recovery workflow. It does not publish the internal protocol or authorize cloning private network APIs. The project may implement an independent, transparent workflow only where package provenance, device matching, authorization, and transport behavior are documented and legally usable.

Source: https://support.lenovo.com/br/pt/solutions/ht102605-how-to-use-rescue-and-smart-assistant-lenovo-moto-smart-device-with-android-system


## Third-party Linux research: LMN Flash (read-only evaluation only)

On 2026-12-31, the source code and README of [HikariCalyx/lmnflash](https://github.com/HikariCalyx/lmnflash) were inspected as a possible Linux alternative for firmware lookup. The project documents Linux x86_64 builds, Lenovo ID browser login via the `softwarefix://` callback, model-based firmware lookup, and Motorola factory package handling through `flashfile.xml`.

The source in `src/firmware.rs` exposes a model lookup flow: `fetch_model_match_params(model, token, client_uuid)` requests the catalog's discriminator fields, and `fetch_firmware_by_model(...)` submits the selected values to the firmware lookup endpoint. This suggests a model-only lookup can be attempted without supplying an IMEI. It does not establish that the catalog returns an exact XT2055-2 package, nor that the returned package is authorized or safe for this handset.

Important limitations and privacy observations:

- The README describes Smartphone Flash as a write-capable workflow that executes a Motorola `flashfile.xml` package through `mfastboot` or built-in Fastboot. The application also documents single-partition flashing and other device-modifying features. It must not be treated as a lookup-only application.
- The Fastboot autofill implementation in `src/fastboot_info.rs` reads `getvar all` and maps fields including serial number and IMEI. Do not use **Fill from fastboot** for this initial research, and do not share raw `getvar all` output.
- The inspected Fastboot information path does not demonstrate a MediaTek BROM/Preloader/DA rescue backend. A package containing `flashfile.xml` is not evidence of a powered-off MediaTek recovery path.
- The repository's model lookup uses Lenovo service endpoints and a Lenovo ID bearer token. Do not extract, log, share, or embed account tokens, and do not bypass service authentication or integrity checks.
- No exact XT2055-2 / `blackjack_64` catalog match, Brazilian channel match, or locked-bootloader rescue support has been verified.

Project decision: LMN Flash may be used as an external research reference for a manual model-based catalog lookup only. Do not integrate its flash executor, private service protocol, credentials, or destructive actions into this project. Do not start a flash or export/run a flash script. A catalog result must be independently checked against the exact XT2055-2 identity, region/channel, package metadata, provenance, and documented transport before any further decision.

References: [LMN Flash README](https://github.com/HikariCalyx/lmnflash/blob/main/README.md), [firmware lookup implementation](https://github.com/HikariCalyx/lmnflash/blob/main/src/firmware.rs), [Fastboot information implementation](https://github.com/HikariCalyx/lmnflash/blob/main/src/fastboot_info.rs), [firmware flash UI](https://github.com/HikariCalyx/lmnflash/blob/main/src/firmware_flash.rs).


## Implemented read-only ZIP firmware inspection

The `firmware` module provides `inspect_zip_package(&Path)`. It reads a ZIP package without extracting entries, writing package contents, or executing embedded scripts. The result includes the archive byte size, SHA-256 digest, and an inventory of entry names, compressed/uncompressed sizes, CRC32 values, and directory flags.

Safety bounds are enforced before returning a result: archive size is limited to 8 GiB, entry count to 20,000, each expanded entry to 8 GiB, aggregate expanded size to 16 GiB, and each entry's declared compression ratio to at most 10,000:1. The archive is hashed as a bounded stream and then rewound for ZIP metadata inspection through the same open file handle. A size change observed between the initial file metadata and the completed hash is rejected.

Entry names are untrusted archive metadata and must never be used as output paths. The inspector does not extract entries, validate Motorola signatures, establish package provenance, parse or execute `flashfile.xml`, verify device compatibility, or authorize flashing. SHA-256 identifies the exact bytes inspected; it does not prove authenticity by itself.

Unit tests cover the SHA-256 known-answer vector and rejection when the configured hash limit is exceeded. CI results must be checked for the commit that introduces this module before treating the implementation as validated.


## Implemented read-only flashfile XML metadata inventory

The `flashfile` module exposes `parse_flashfile_xml(&[u8])` and performs bounded, non-executing XML parsing. It inventories recognized operation, partition, and file-reference attributes using conservative aliases (for example, `operation`/`op`, `partition`/`part`, and `filename`/`file`). It does not assume that these aliases cover every Motorola package schema.

Input is limited to 4 MiB, 50,000 XML events, nesting depth 64, 64 attributes per element, 4 KiB per recognized metadata value, and 4,096 collected references. DTD declarations are rejected. File references are treated as untrusted archive metadata; absolute paths, traversal components, drive-prefixed paths, backslashes, and NUL bytes are rejected.

This parser does not extract referenced files, execute or translate commands, verify signatures, establish package provenance, or decide device compatibility. It is an inventory aid only. The exact XT2055-2 firmware package schema still requires validation against a legally obtained, trusted package fixture before adding schema-specific interpretation.


## Integrated read-only flashfile ZIP inventory

The ZIP inspector now searches the archive inventory for a unique, non-directory entry whose basename is `flashfile.xml` (case-insensitive). If found, it reads that entry directly from the open ZIP archive without extracting it, enforces a 4 MiB decompressed-byte limit, and passes the bytes to the bounded XML parser. More than one candidate is rejected as ambiguous; an archive without a candidate remains inspectable and reports no parsed manifest.

The ZIP inventory rejects exact duplicate entry names rather than selecting one arbitrarily. It builds a set of validated non-directory entry names and uses it to compare XML references efficiently. The resulting `FlashfileArchiveReport` compares each unique XML file reference against exact, case-sensitive non-directory ZIP entry names and separates present from missing references. References are not normalized into filesystem paths, resolved outside the archive, or executed. A present reference is only an inventory match: it does not establish that the file is a valid image, that its contents match a signature or hash, or that the operation is appropriate for XT2055-2.

The manifest remains untrusted metadata. The integration does not extract package contents, interpret command syntax, validate Motorola package authenticity, infer device compatibility, select a transport, or authorize any write operation.

The ZIP integration has regression tests covering present and missing file references, multiple manifest candidates, archives without a manifest, and the decompressed manifest size limit. These tests exercise ZIP creation and inspection using temporary files in the system temp directory; they do not execute any package operation.


## Explicit streaming ZIP payload verification

The firmware module also exposes `verify_zip_payload(&Path)` as a separate, opt-in integrity pass. It streams every non-directory entry to EOF through the ZIP reader, discarding data into a fixed 64 KiB buffer and never extracting or retaining payloads. The ZIP reader validates each entry's CRC-32 when the stream reaches EOF; the verifier independently counts actual expanded bytes and checks them against the declared per-entry size and the 8 GiB per-entry / 16 GiB aggregate limits.

This pass is intentionally not part of `inspect_zip_package`: a multi-gigabyte factory package can require substantial CPU and storage I/O to decompress fully. It is bounded by the existing archive, entry-count, per-entry expanded-size, and aggregate expanded-size limits, but those limits do not provide a strict wall-clock or CPU-time guarantee. The caller should expose it as a distinct operation with progress/cancellation support before integrating it into a GUI workflow.

Encrypted entries and unsupported ZIP features are rejected by the ZIP reader and reported as unsupported; the application must not request passwords, bypass encryption, or treat a skipped entry as verified. A successful result means only that all supported payload streams reached EOF with matching CRC-32 and declared expanded sizes. CRC-32 is an accidental-corruption check, not a cryptographic authenticity check; the SHA-256 archive digest still does not prove Motorola provenance, signature validity, device compatibility, or authorization to flash.

Tests cover successful streaming verification of multiple entries and rejection when a central-directory CRC is corrupted. The operation remains read-only and does not communicate with or modify a connected device.


## Firmware authenticity boundary

The project does not currently possess an independently trusted Motorola firmware-signing key or a documented signature format for the factory ZIP/`flashfile.xml` package used by this target. Android OTA package signatures and AVB VBMeta signatures are distinct mechanisms and must not be assumed to apply to every Motorola factory-service package. See [Firmware trust and authenticity](FIRMWARE_TRUST.md) for the evidence requirements and fail-closed policy.

A successful SHA-256/ZIP CRC verification is not firmware provenance. Until the relevant signature format, trusted key, and model/channel binding are established, authenticity remains **unknown / not verified**. No write-capable device operation is enabled.

## Implemented read-only MediaTek Scatter inventory

The `scatter` module exposes `parse_scatter(&[u8])` and parses a bounded subset of MediaTek Scatter metadata: platform, project, storage, partition index/name, image filename, download flag, and partition type. The parser limits input to 4 MiB, 100,000 lines, 1,024 partitions, and 4 KiB per metadata value. It rejects malformed or duplicate partition identifiers, duplicate recognized fields, unsafe archive-relative image names, invalid download flags, and downloadable entries without an image reference.

The `is_download` value is retained strictly as untrusted inventory metadata. Scatter `file_name` references are additionally constrained as ZIP-entry names: empty components, repeated or trailing separators, dot components, colon syntax in any component, backslashes, and ASCII control characters are rejected. These names are never resolved against the host filesystem or extracted. It is not converted into a Fastboot command, SP Flash Tool operation, or authorization decision. The parser does not open image files, interpret partition addresses, execute package scripts, infer device compatibility, or perform device I/O. The initial tests use synthetic fixtures; the exact XT2055-2 package remains a real-world fixture to validate before relying on schema-specific assumptions.

The ZIP inspector also detects a unique non-directory file whose basename ends in _Android_scatter.txt (case-insensitive), reads it in place with a 4 MiB cap, and parses it through parse_scatter. It reports the scatter's platform/project/storage, partition inventory, and which is_download: true image filenames exactly match non-directory ZIP entry names. The detailed report preserves each downloadable partition-to-filename association, whether that exact ZIP entry exists, and the number of downloadable partitions sharing the same filename. Shared references are informational and are not rejected automatically. Exact duplicate ZIP entry names are rejected. Distinct paths that collide under ASCII case-insensitive comparison are surfaced as portability warnings, while Scatter resolution remains exact and case-sensitive. ZIP paths reject empty or dot components and colon syntax in every component (including Windows alternate data stream forms); a single trailing slash is permitted for directory entries. Unicode normalization/case-fold collisions are not inferred. Multiple Scatter candidates are rejected as ambiguous. Missing image references are reported, not repaired or fetched. Regression tests exercise collision reporting through a real synthetic ZIP and prove that a Scatter reference with different letter case remains missing; the portability warning never becomes a fallback resolver.

This integration remains read-only: it does not parse partition addresses into write plans, execute the Windows batch file, invoke SP Flash Tool, invoke Fastboot, or infer that a package is safe/compatible to flash. The XT2055-2 archive structure supplied during development is the motivating real-world shape; the parser's automated tests still use synthetic fixtures, so a local run against the exact 1.95 GB package is required to confirm the end-to-end inventory before treating its output as validated.


## Reuse audit and transport selection

See [REUSE_AUDIT.md](REUSE_AUDIT.md) for the source-level assessment of MTKClient, SWAT, Moto Flash Tool, and Motorola Software Fix. The audit distinguishes license compatibility, reusable ideas, unsafe implementation patterns, and device-specific unknowns.

Current decision:
- Keep the Rust diagnostics and firmware-inspection core.
- Treat MTKClient as a GPL-3.0 protocol research/reuse candidate only after auditing the exact MT6765 code paths and authorization behavior.
- Do not reuse SWAT's flash executor: it requires an unlocked bootloader and uses shell-built commands.
- Study Moto Flash Tool's firmware workflow, but do not port its shell command construction or broad `getvar all` collection.
- Use Motorola Software Fix as the official workflow reference; its public documentation does not establish the powered-off transport or XT2055-2 support.
- Do not select BROM/Preloader solely from the MT6765 chipset or USB enumeration.

No write-capable transport is enabled. The firmware package's `fastboot signature signature_frp` branch remains an unverified package-specific behavior, not an authorization implementation we can safely reproduce without authoritative semantics and device-specific validation.


The package's `signature_frp` file is now surfaced by the read-only firmware inspector. AOSP Fastboot source confirms a 256-byte `signature` command transport (download payload followed by raw `signature` command), which matches the inspected artifact size and the package script's command shape. This does not establish Motorola bootloader acceptance or authorization semantics. The application only inventories the file; it does not send it or flash.

## Implemented read-only firmware preflight

The `preflight` module compares allowlisted ADB identity observations with parsed firmware Scatter metadata for the XT2055-2 target. It checks manufacturer, device codename, hardware SKU, SoC platform, Scatter platform/project/storage, and exact presence of downloadable image references. The desktop shell additionally supports a Fastboot-only partial preflight using the bootloader product identifier and lock observation; it never upgrades that partial result to full compatibility.

The CLI exposes this comparison through `firmware-inspect --preflight <firmware.zip>`. It requires exactly one ADB-visible device in the normal authorized `device` state, then queries only the existing fixed getprop allowlist. It does not print the device serial, query IMEI/serial properties, reboot, or invoke Fastboot.

Assessment results distinguish metadata consistency, mismatch, and incomplete observations. A metadata match is not a flash-compatibility guarantee: Android properties are observations rather than cryptographic attestation, Scatter data is untrusted package metadata, and image filename presence does not validate image contents or partition mapping. The `signature_frp` artifact is reported only by presence/size; it is never transmitted or treated as authorization. The report permanently exposes `write_operations_enabled = false`.

The CLI does not accept multiple devices or choose one implicitly. No ADB-visible device, multiple devices, unauthorized/offline state, or incomplete identity query causes preflight to stop rather than guess. No write-capable transport is introduced.


### MediaTek USB session observations

The desktop UI keeps a bounded in-memory history of the last 10 manual USB descriptor snapshots. Each entry contains only the local time and aggregate stage counts; it does not retain USB identifiers, serial strings, or device-specific identifiers. There is no background polling or hotplug watcher. A snapshot with descriptor-read warnings and no confirmed MediaTek device is shown as inconclusive, not as proof that BROM is absent. The history is discarded when the application session ends.


The passive observer models each manual snapshot as `NotDetected`, `DevicesObserved`, or `Inconclusive`. A clean enumeration with no MediaTek VID is `NotDetected`; zero confirmed devices plus descriptor-read warnings is `Inconclusive`; any readable MediaTek device yields `DevicesObserved`, while warnings remain attached. This avoids conflating a clean negative observation with partial enumeration failure. The state is a descriptor-level observation, not proof of hardware absence, BROM protocol readiness, or authorization.

The observer preserves independent per-device stage classifications when multiple MediaTek USB devices are present in the same snapshot. Regression coverage includes simultaneous BROM-mapped, Preloader-mapped, and unmapped product IDs. The UI explicitly states for each observation that VID/PID and interface descriptors do not verify the phone model (including XT2055-2); model identity must come from the separate, limited ADB identity preflight and remains an observation rather than cryptographic attestation.


A captura manual é somente um snapshot de descritores USB, não uma sessão de transporte MediaTek. Os estados `NotDetected`, `DevicesObserved` e `Inconclusive` descrevem apenas o resultado da enumeração. Nenhum deles indica prontidão de protocolo ou autorização. Não existe estado de sessão BROM/Preloader ativo: o observador não executa handshake, não envia DA, não inicia SLA/DAA/SBC, não autentica, não lê/escreve memória e não mantém uma conexão USB aberta. Qualquer futura modelagem de sessão ativa depende primeiro de um contrato oficial autorizado para o XT2055-2 e deve permanecer separada do observador passivo.


## Android Sparse integrity and resource handling

The Sparse inspector supports the version-1 format family with forward-compatible minor versions and bounded header extensions. It validates logical block coverage and computes the standard reflected IEEE CRC-32 over the expanded logical image without materializing that image. RAW payload is streamed; FILL is synthesized through a fixed buffer; DONT_CARE zero runs use GF(2) matrix advancement so multi-GiB ranges do not require a byte-by-byte scan. Each CRC32 chunk is checked at its position in the logical stream. A non-zero header `image_checksum` is also checked against the completed logical image; zero is reported as not supplied. CRC is an integrity check only and does not authenticate firmware. Sparse parsing remains read-only and never emits a device write plan.
