# Upstream reuse audit: MediaTek transports

Audited upstream projects (2027-01-01):

- [R0rt1z2/moto-experiments](https://github.com/R0rt1z2/moto-experiments) — MIT.
- [bkerler/mtkclient](https://github.com/bkerler/mtkclient) — GPL-3.0.

This document records reusable implementation boundaries. It does not claim physical validation on XT2055-2.

## Reuse already represented in this codebase

### Preloader serial identification

The current `src/mediatek_preloader.rs` follows the same read-only sequence documented by `moto-experiments/src/device.py` and `src/commands.py`:

1. Discover serial interface by VID/PID `0E8D:2000`.
2. Send synchronization bytes `A0 0A 50 05` and validate complements `5F F5 AF FA`.
3. Query `GET_HW_CODE (0xFD)`.
4. Query `GET_HW_SW_VER (0xFC)`.
5. Validate status fields and return only the hardware identity fields required by this application.

The Rust implementation intentionally improves on the upstream example in several places: bounded retries/deadlines, partial-read handling, explicit validation of command echoes, typed failure categories, and no indefinite wait. In particular, the upstream `Device.echo()` currently reads the response but has its equality check commented out; this project must retain strict echo validation rather than copying that defect.

The upstream project documents Motorola G13/G23 and G24/G24 Power examples; it does not establish XT2055-2 support. Its serial protocol is not the raw USB BROM transport.

### Raw USB BROM transport reference

The mtkclient transport is split across:

- `mtkclient/Library/Port.py`: transport selection and protocol orchestration.
- `mtkclient/Library/Connection/usblib.py`: PyUSB/libusb device selection, configuration/interface handling, endpoint I/O and control transfers.
- `mtkclient/Library/Connection/devicehandler.py`: shared device I/O abstractions.
- `mtkclient/Library/mtk_preloader.py`: Preloader/BROM protocol layer.

The useful architectural reuse is the separation between USB discovery, interface/endpoint transport, and protocol commands. Its USB path uses bulk IN/OUT endpoints and a different handshake path from the serial Preloader implementation. The current Rust USB observer only reads descriptors; it does not claim interfaces or perform transfers.

## Integration decision

Do not shell out to the general-purpose mtkclient CLI from the GUI. It is a broad service tool with many command paths beyond this application's read-only scope; wrapping it as a subprocess would not provide a sufficiently narrow safety contract.

Do not embed the Python implementation as a second runtime in this Rust/Tauri application. That would add a Python deployment/runtime dependency and split device ownership, logging, cancellation, and error handling across two stacks.

For any future authorized transport component, prefer a narrow Rust adapter with explicit traits for device discovery, interface ownership, bulk I/O, deadlines, cancellation, and sanitized errors. Port only the transport abstractions required by the application and keep protocol commands in a separate module. Preserve GPL-3.0 notices and attribution for any code adapted from mtkclient; preserve MIT attribution for any code adapted from moto-experiments.

## Explicitly excluded from this application's current read-only scope

- DA upload/jump and arbitrary code execution.
- SLA/DAA/SBC bypass, security-disable, authentication circumvention, or credential/token extraction/replay.
- Arbitrary memory read/write, partition read/write, erase, format, or unlock.
- Importing broad mtkclient command dispatch into the desktop application.

## Evidence still required

- A physical XT2055-2 capture proving which USB interface/alternate setting and endpoint pair are actually exposed in the intended BROM state.
- A documented, authorized device-specific transport contract before any active service protocol is considered.
- A controlled hardware test before claiming that any transport or recovery flow works on XT2055-2.

A VID/PID match, descriptor snapshot, firmware Scatter, or local DA file is not proof of a protocol session, device identity, authorization, or safe flash compatibility.
