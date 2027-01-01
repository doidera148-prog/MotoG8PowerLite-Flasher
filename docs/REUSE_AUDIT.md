# Reuse audit: Motorola / MediaTek firmware tools

Audit date: 2026-12-31

This document records source-level findings for candidate projects. It is not a compatibility or authorization determination for XT2055-2.

## Target constraints

- Device: Motorola Moto G8 Power Lite, SKU XT2055-2, device name `blackjack`.
- Reported bootloader state: locked.
- Firmware package under investigation: `QODS30.163_7_32_2202_220323_user_SIGN_011_SVC1.zip`.
- Package inventory identifies MediaTek MT6765 / `blackjack_64`, 72 ZIP entries and 21 Scatter entries marked for download.
- The package has no `flashfile.xml`; its `flash_all.bat` is a separate Fastboot-oriented script.
- No write operation has been tested or authorized on the device.

## Candidate assessment

### MTKClient — https://github.com/bkerler/mtkclient

- License: GPL-3.0 (repository LICENSE and project metadata).
- Language: Python.
- Scope: MediaTek device communication, Download Agent handling, flash read/write and low-level service operations.
- Reuse decision: candidate for protocol research and, subject to a module-by-module license/security review, possible GPL-3.0-compatible code reuse.
- Important limitation: the project documents exploitation and low-level operations. Its existence does not establish that XT2055-2 accepts a given DA, that BROM/Preloader is available, or that SLA/DAA authorization succeeds. Do not import exploit, bypass, or unauthorized write paths.
- Next technical gate: map the exact MT6765 transport/DA code paths and identify whether they support only documented/authorized handshakes. Confirm the package's DA and device handshake requirements from authoritative evidence before any transport integration.

### SWAT Rescue Tool — https://github.com/irixaligned/swat-rescue-tool

- License: MIT.
- Language: Python.
- Scope: Motorola-oriented Fastboot XML step runner.
- Source finding: README explicitly requires an unlocked bootloader. The implementation uses shell command strings and offers options to ignore image MD5 checks or disable AVB.
- Reuse decision: do not reuse its flashing executor. Its XML parsing and workflow organization may be studied; any adapted code must be independently bounded, typed, and tested.
- Device fit: not a solution for the currently locked XT2055-2.

### Moto Flash Tool — https://github.com/Vachounet/moto_flash_tool

- Declared package license: ISC in package.json. No root LICENSE file was found in the inspected paths; confirm copyright/notice obligations before copying source.
- Language: JavaScript / Node.js.
- Scope: Motorola firmware lookup/download and Fastboot flashing, including A/B workflows.
- Source finding: Fastboot execution is assembled as a shell command string and uses `child_process.exec`; device discovery invokes `fastboot getvar all`.
- Reuse decision: architecture and workflow may be studied, but do not port its process execution or broad device-information collection. Our Rust backend must use argument arrays, narrow allowlisted queries, redacted logs, and explicit device selection.
- Device fit: no evidence found that it supports this XT2055-2 package or locked-bootloader recovery.

### Motorola / Lenovo Software Fix

- Official reference: https://support.lenovo.com/br/pt/solutions/ht102605
- The public documentation describes an official Windows recovery application and Fastboot-based phone rescue, plus a powered-off rescue path. It does not publish the low-level powered-off transport protocol or prove XT2055-2 support.
- Reuse decision: use as the behavioral reference for supported official recovery. Do not infer BROM, Preloader, SP Flash Tool, or a public authorization API from the user-facing documentation.

### Penumbra

- The previously supplied repository reference could not be independently fetched under the supplied owner/name during this audit.
- Reuse decision: none until the exact canonical repository URL, source tree, and license are verified. Do not rely on prior unverified descriptions of its language, supported chipset, or authorization behavior.

## Firmware-specific findings already established

- The ZIP inventory reports Scatter platform MT6765, project `blackjack_64`, storage EMMC, 58 partitions and 21 entries marked `is_download: true`.
- All 21 referenced image filenames were found in the ZIP.
- The ZIP contains `flash_all.bat`, `signature_frp`, MediaTek Scatter and DA-related support files, but no `flashfile.xml`.
- The batch file's text includes Fastboot device enumeration, a locked-state branch invoking `fastboot signature signature_frp`, partition flash operations, `fastboot erase signature`, and reboot.
- This is static script inspection only. The semantics, authorization guarantees, device/slot targeting, and compatibility of the `signature` command have not been independently established. Do not translate this script into an executable workflow yet.
- Presence of a DA binary or `signature_frp` file is not proof of authorization or successful installation.

## Architecture decision

Keep the current Rust read-only core. Add future transports only behind a typed interface with separate capability discovery and explicit authorization state. A transport must not be selected merely because the chipset is MediaTek or because USB enumeration succeeds.

Before enabling any write capability, require all of the following:

1. Primary-source evidence that the exact XT2055-2 / `blackjack_64` firmware package and current bootloader state are supported.
2. A documented, legitimate authorization path for this exact device and package.
3. A validated mapping between package metadata, device partitions, and active/inactive slot behavior.
4. A preflight plan that identifies every partition and data-loss consequence without executing writes.
5. Tests using fixtures/mocks and a separate explicit hardware validation plan.

No flashing, unlocking, erasing, format, auth bypass, or device write was performed during this audit.


## Additional MTKClient source review

A source-level search confirms that MTKClient contains an MT6765 chip configuration and an MT6765 stage-1 target. This establishes chipset-family code support only; it does not establish support for the Motorola `blackjack_64` board, its preloader build, its DA package, or its locked-bootloader recovery procedure.

The reviewed MTKClient usage documentation explicitly documents exploit/bypass flows for SLA, DAA, and SBC. Its Chinese README also states that there is no public solution for devices with DAA, SLA, and remote verification enabled. The code includes dedicated SLA challenge/signature paths and exploit-related security handling.

Consequences for this project:
- Do not treat MTKClient's bypass routines as a legitimate Motorola authorization mechanism.
- Do not copy or invoke exploit, patcher, security-disable, or bypass code.
- Its documented `--stock` mode and DA protocol code may be studied separately, but only after proving that the device's actual handshake is supported without defeating its security controls.
- MT6765 support alone is insufficient. We still need exact evidence for the XT2055-2 preloader, DA compatibility, security configuration, and an authorized service path.
- The previously observed DA Auth indication from LMN Flash remains a tool-reported observation, not a cryptographic or vendor-confirmed attestation.

References:
- MTKClient chip configuration: https://github.com/bkerler/mtkclient/blob/main/mtkclient/config/brom_config.py
- MTKClient usage and documented security bypass scope: https://github.com/bkerler/mtkclient/blob/main/README-USAGE.md
- MTKClient Preloader handshake implementation: https://github.com/bkerler/mtkclient/blob/main/mtkclient/Library/mtk_preloader.py
- MTKClient DA handler: https://github.com/bkerler/mtkclient/blob/main/mtkclient/Library/DA/mtk_da_handler.py


## AOSP Fastboot signature command source review

The AOSP Fastboot source contains a built-in `signature <file>` command. In the reviewed AOSP implementation it:
- reads the supplied file;
- rejects it unless its length is exactly 256 bytes;
- sends the bytes using the Fastboot `download` operation with the data label `signature`;
- then issues the Fastboot raw command `signature`.

The same AOSP source also uses per-image `.sig` files before flashing in its legacy `flashall` flow. These are separate behaviors and must not be conflated with the package's standalone `signature_frp` artifact.

The XT2055-2 package's inspected batch file invokes `fastboot signature signature_frp` in its locked-bootloader branch, and the ZIP inventory previously measured `signature_frp` at 256 bytes. This is strong evidence that the package expects the AOSP-compatible Fastboot signature transport shape. It is **not** proof of what the Motorola bootloader validates, whether this particular blob is valid for this device/build, or whether successful signature installation authorizes every subsequent partition operation.

Implementation decision:
- The CLI now reports whether the exact root-level `signature_frp` ZIP entry exists and whether its uncompressed size is 256 bytes.
- This is metadata inventory only. The application does not send the artifact, invoke Fastboot `signature`, or start flashing.
- Any future implementation must preserve the package's original signature artifact byte-for-byte and let the target bootloader accept or reject it. It must never synthesize, patch, substitute, or bypass the signature.
- Before enabling the operation, validate the original package's complete script ordering, the Motorola-specific bootloader response semantics, product/board checks, slot mapping, and failure behavior against authoritative evidence or an explicitly authorized controlled test.

Primary source:
- AOSP Fastboot signature implementation: https://android.googlesource.com/platform/system/core/+/9449376/fastboot/fastboot.c (see `signature` command around lines 1149-1156 and signature handling around lines 717-725).


## Additional repository reuse review — MediaTek Preloader / Motorola experiments

Audit date: 2027-01-01

### R0rt1z2/moto-experiments
- Repository: https://github.com/R0rt1z2/moto-experiments
- License: MIT.
- Declared supported devices: Motorola G13/G23 (MT6768) and G24/G24 Power (MT6768). It does **not** declare XT2055-2 / MT6765 support.
- Reusable research: its `src/device.py` locates the MediaTek Preloader serial interface by VID/PID `0E8D:2000`, performs the Preloader byte-echo handshake, and exposes read-only identification commands for HW code and HW/SW version. This is useful evidence for the Preloader path and a candidate reference for a narrowly scoped, read-only identification transport.
- Not reusable for this project: `preloader-relay.py` has a mode that uploads and jumps to a DA/payload. The README says the relay uses an extracted custom DA from paid-tool traffic; its own description says the payload can execute arbitrary code. The repository's primary purpose includes reverse engineering paid-tool methods and unlocking/rooting/flashing. Do not import its relay, payloads, extracted DAs, or write/execute paths.
- Device-fit conclusion: the Preloader handshake code is a protocol reference, not proof that its DA or complete service sequence works on XT2055-2. The repository's declared device support is MT6768, not MT6765.

### bkerler/mtkclient
- Repository: https://github.com/bkerler/mtkclient
- License: GPL-3.0.
- Its `mtkclient/Library/Port.py` provides an established USB/serial transport abstraction, device waiting, endpoint I/O and handshake handling. The project also has distinct Preloader and BROM communication layers.
- Reuse decision: prefer adapting/reusing the existing transport concepts and protocol code under GPL-3.0 compliance rather than inventing a second transport. Perform a file-by-file review and preserve attribution/license notices if code is copied.
- Exclude exploit, security-disable, SLA/DAA/SBC bypass, authentication circumvention, arbitrary memory access, DA upload/jump, and partition write/erase paths. The presence of MT6765 support does not prove support for the exact `blackjack_64` preloader/DA or an authorized recovery procedure.

### Integration decision for XT2055-2
1. Do not build a new MediaTek protocol stack from scratch.
2. First reuse the existing project's current passive USB discovery and extend it with the proven Preloader transport/handshake pattern from the reviewed projects, limited initially to read-only hardware identification (for example, HW code and HW/SW version). Do not collect MEID/SOC-ID or other unique/security identifiers.
3. Treat `0E8D:2000` as a Preloader transport candidate; treat a successful protocol response as stronger evidence than VID/PID alone. Do not label the session BROM merely because Preloader handshake succeeded.
4. Keep BROM and Preloader as distinct protocol states. Reuse MTKClient's existing state/transport implementation where compatible instead of translating its entire codebase blindly.
5. No DA upload, jump, auth bypass, partition write, erase, or format is included in this reuse step. Any future write path requires a documented authorization contract and exact XT2055-2 compatibility evidence.

Reviewed source files:
- https://github.com/R0rt1z2/moto-experiments/blob/main/src/device.py
- https://github.com/R0rt1z2/moto-experiments/blob/main/src/commands.py
- https://github.com/R0rt1z2/moto-experiments/blob/main/preloader-relay.py
- https://github.com/bkerler/mtkclient/blob/main/mtkclient/Library/Port.py
- https://github.com/bkerler/mtkclient/tree/main/mtkclient/Library/Connection
