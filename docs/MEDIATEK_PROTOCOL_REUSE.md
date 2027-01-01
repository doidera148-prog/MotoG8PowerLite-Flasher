# MediaTek protocol reuse notes

This implementation reuses protocol behavior documented in public projects rather than inventing a parallel protocol.

## Reused references

- `R0rt1z2/moto-experiments` (MIT): `src/device.py` implements the Preloader synchronization sequence and read-only `GET_HW_CODE` (`0xFD`) / `GET_HW_SW_VER` (`0xFC`) identification commands.
- `bkerler/mtkclient` (GPL-3.0): `mtkclient/Library/Port.py` and `mtkclient/Library/Connection/seriallib.py` provide established serial transport behavior, device detection, bounded retries, and tolerance for short serial reads. Its `mtkclient/config/usb_ids.py` also lists additional MediaTek Preloader PIDs (`2001`, `201D`, `20FF`, `3000`, `6000`), now recognized as candidates rather than asserted device stages.

Upstream source links:
- https://github.com/R0rt1z2/moto-experiments/blob/main/src/device.py
- https://github.com/R0rt1z2/moto-experiments/blob/main/src/commands.py
- https://github.com/bkerler/mtkclient/blob/main/mtkclient/Library/Port.py
- https://github.com/bkerler/mtkclient/blob/main/mtkclient/Library/Connection/seriallib.py
- https://github.com/bkerler/mtkclient/blob/main/mtkclient/config/usb_ids.py

## What is now integrated

The implementation deliberately keeps two different discovery paths separate:

- `src/mediatek_usb.rs` passively enumerates MediaTek VID/PID and USB interface/endpoint descriptors. It labels `0E8D:2000` as the exact Preloader PID known to the project, and `2001`, `201D`, `20FF`, `3000`, `6000` as generic MTKClient Preloader candidates. These additional IDs are not proof that a serial port exists or that the XT2055-2 uses them.
- `src/mediatek_preloader.rs` opens a serial port and performs protocol I/O only when its USB metadata is exactly VID/PID `0E8D:2000`. The additional PIDs are intentionally excluded from serial probing: MTKClient's USB table associates `0E8D:6000` with interface index 2, and its other IDs may use raw USB interfaces rather than a serial endpoint. A future raw-USB path requires separate, documented device-specific evidence and approval.

The strict `0E8D:2000` serial probe implements:
- The Preloader synchronization bytes `A0 0A 50 05` and their expected complementary responses.
- Read-only `GET_HW_CODE` (`0xFD`) and `GET_HW_SW_VER` (`0xFC`).
- Bounded reads that tolerate short timeout gaps rather than assuming every serial read returns the requested length.
- MT6765 HWCODE comparison against `0x0766`.

A unit test pins the serial-probe allowlist: only `0E8D:2000` is eligible; BROM PID `0003`, the additional Preloader candidate PIDs, and matching PIDs from other vendors are rejected. These commands identify a Preloader serial endpoint; they do not identify or establish a BROM session.

The Rust implementation is an adaptation of protocol behavior, not a wholesale copy of either upstream codebase. The existing project remains GPL-3.0-only. Any future direct code copy from MTKClient must preserve GPL-3.0 notices and be reviewed for license compatibility; code from moto-experiments retains its MIT attribution.

## Platform enumeration

The `serialport` crate uses its default Linux `libudev` backend so USB VID/PID metadata is available when enumerating serial ports. Linux CI installs `libudev-dev`. Without that backend, a Linux port can be enumerated without USB VID/PID metadata and the strict `0E8D:2000` filter would miss it.

## Deliberate scope boundary

This is Preloader identification only. A successful response proves that the candidate serial endpoint answered the Preloader protocol commands; it does not prove a BROM session, authenticate the handset, or establish compatibility with a service DA.

Not included: MEID/SOC-ID reads, certificate/authentication exchange, SLA/DAA/SBC bypass, DA upload/jump, arbitrary memory access, partition writes, erase, or format.

## Device compatibility status

The upstream Motorola experiments repository declares other Motorola/MediaTek device families and does not establish XT2055-2 compatibility. MTKClient is a broad MediaTek implementation but does not, by itself, prove that this specific XT2055-2 firmware/Preloader/DA combination is supported. Physical validation on the target handset remains required.


## USB timeline transition handling

The timed observer retains a monotonic `brom_seen` flag for the full capture window. A later Preloader PID observation is therefore detected even if one or more intermediate enumerations contain no MediaTek device. This avoids requiring BROM disconnect and Preloader arrival to occur in adjacent samples. The event is still only a VID/PID sequence; it is not a BROM handshake, Preloader handshake, or device identity assertion. Unit tests cover the empty-sample gap, Preloader-before-BROM, simultaneous presence, and missing-Preloader cases.

The UI/API stage key `preloader_pid_matched` intentionally describes only the exact USB PID match. It must not be rendered as a completed Preloader protocol handshake. A successful serial handshake + GET_HW_CODE/GET_HW_SW_VER remains a separate explicit action.

## Protocol review: serial Preloader versus raw USB BROM

A closer comparison of the upstream implementations confirms that these are distinct transports and must not be merged into one generic “BROM mode” state:

- `moto-experiments/src/device.py` opens the `0E8D:2000` serial interface at 115200 baud. Its synchronization loop sends `A0` until `5F`, then checks `0A/F5`, `50/AF`, and `05/FA`. Its read-only identification commands are `FD` and `FC`.
- `mtkclient/Library/Port.py` has separate CDC/serial and raw USB paths. Its raw USB BROM path configures line coding/control state and performs the same complementary-byte synchronization over USB endpoints. That is not evidence that a `0E8D:0003` device exposes a serial port or that the XT2055-2 can use the same path without device-specific validation.
- The current implementation deliberately follows the serial Preloader reference only. It does not send transfers to the BROM candidate PID `0003`. The passive USB endpoint inventory is not a transport connection.

The current serial probe is stricter than the reference helper in one important respect: it checks the command echo byte rather than merely consuming it. This is intentional. The `FC` response is represented as the one-byte command echo followed by four little-endian 16-bit fields (subcode, HW version, SW version, status); `FD` is the echo followed by HWCODE and status. Both status fields must be zero.

### Diagnostic classification

The Preloader report now differentiates:
- port enumeration failure and no matching serial candidate;
- port open failure;
- handshake timeout versus a returned but unexpected handshake byte;
- identification command timeout versus malformed/unsuccessful protocol response;
- mixed results when multiple candidate ports produce different outcomes.

Timeouts are not treated as proof that the handset is absent or that it is in the wrong boot stage. They can also reflect USB timing, host scheduling, driver behavior, cable/power instability, or another process owning the port. The report intentionally omits port names and serial strings.

### Evidence boundary and next validation

A CI pass validates compilation, unit tests, Clippy, and packaging; it does not validate electrical/USB behavior on the XT2055-2. The next hardware check must capture, without writes:
1. the exact USB VID/PID and interface descriptors observed by the host;
2. whether the serial candidate appears as `0E8D:2000`;
3. whether the bounded serial handshake succeeds;
4. the returned HWCODE and version fields, compared with the expected MT6765 HWCODE `0x0766`.

If the phone appears only as raw USB BROM (`0E8D:0003`), the present serial Preloader probe is not applicable. That result should be recorded as a separate transport requirement, not “fixed” by broadening the serial PID allowlist or assuming a Preloader-to-BROM transition.


## USB endpoint descriptor semantics

The passive inventory stores libusb's decoded endpoint transfer type as `transfer_type`; it does not retain the raw USB bmAttributes byte. The bulk-pair predicate therefore checks the decoded Bulk type, endpoint number nonzero, endpoint-address reserved bits clear, and opposite IN/OUT directions. It must not claim to validate reserved bits in bmAttributes because those bits are not exposed by the current model. A matching pair remains only a transport candidate, not proof of a compatible BROM protocol.

## Timed observer: partial descriptor failures

The timed USB observer counts a sample as inconclusive when either top-level enumeration reports warnings or any readable MediaTek device has a configuration-descriptor warning. The snapshot may still be classified as `devices_observed` because at least one device was identified; the timeline's inconclusive counter separately preserves the partial-read failure. This avoids presenting a partially readable sample as fully conclusive. These counts remain passive observations and do not establish a BROM protocol session.
