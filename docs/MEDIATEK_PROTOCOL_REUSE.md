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

`src/mediatek_preloader.rs` implements:
- USB serial candidate discovery for VID/PID `0E8D:2000`, plus the additional Preloader candidate PIDs listed by MTKClient (`2001`, `201D`, `20FF`, `3000`, `6000`).
- Passive interface and endpoint descriptor inventory (endpoint address, transfer direction/type, attributes, maximum packet size, interval).
- Per-interface detection of a possible bulk IN + bulk OUT pair. This is only a transport candidate heuristic; it does not claim an interface or send USB transfers.
- The Preloader synchronization bytes `A0 0A 50 05` and their expected complementary responses.
- Read-only `GET_HW_CODE` (`0xFD`) and `GET_HW_SW_VER` (`0xFC`).
- Bounded reads that tolerate short timeout gaps rather than assuming every serial read returns the requested length.
- MT6765 HWCODE comparison against `0x0766`.

The Rust implementation is an adaptation of protocol behavior, not a wholesale copy of either upstream codebase. The existing project remains GPL-3.0-only. Any future direct code copy from MTKClient must preserve GPL-3.0 notices and be reviewed for license compatibility; code from moto-experiments retains its MIT attribution.

## Platform enumeration

The `serialport` crate uses its default Linux `libudev` backend so USB VID/PID metadata is available when enumerating serial ports. Linux CI installs `libudev-dev`. Without that backend, a Linux port can be enumerated without USB VID/PID metadata and the strict `0E8D:2000` filter would miss it.

## Deliberate scope boundary

This is Preloader identification only. A successful response proves that the candidate serial endpoint answered the Preloader protocol commands; it does not prove a BROM session, authenticate the handset, or establish compatibility with a service DA.

Not included: MEID/SOC-ID reads, certificate/authentication exchange, SLA/DAA/SBC bypass, DA upload/jump, arbitrary memory access, partition writes, erase, or format.

## Device compatibility status

The upstream Motorola experiments repository declares other Motorola/MediaTek device families and does not establish XT2055-2 compatibility. MTKClient is a broad MediaTek implementation but does not, by itself, prove that this specific XT2055-2 firmware/Preloader/DA combination is supported. Physical validation on the target handset remains required.
