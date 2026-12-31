# Motorola official recovery and authentication boundary

## Verified official client

Motorola/Lenovo documents **Software Fix (formerly Rescue and Smart Assistant)** as the official PC application for diagnosing devices and reinstalling device software.

The current official download/support documentation lists Windows 10 (64-bit) and Windows 11 (64-bit). The official user guide describes:
- a PC client and a companion Android application;
- login through a browser using a Lenovo ID, Google account, or another supported credential;
- phone recovery through Fastboot Connection when the model is supported and a matching ROM is available;
- a separate model-selection path where product/model are selected and additional selectors such as HW code, SIM count, or target country may be requested;
- an alternate powered-off rescue path, without publicly documenting its low-level USB protocol.

The official documentation explicitly warns that not all features are available on every device. For phones, it documents Fastboot Connection and a separate manual Model Selection path. The manual path asks for Product Name and Model Name; when no matching ROM is found, it may request HW Code, SIM count, or target country. Consequently, general support for Motorola phones is not evidence that the exact XT2055-2 / `blackjack_64` variant has an available rescue package or supported recovery path.

The current Brazilian support article was rechecked on 2026-12-31. It continues to document Software Fix for Windows 10 or later and the two phone rescue paths above. It does not publish a model-specific XT2055-2 eligibility list or a third-party authorization interface.

## What is not publicly established

The reviewed official Software Fix download and user-guide pages do not publish a developer SDK, public authentication API, protocol specification, or authorization contract for third-party flashing applications.

A browser login and a successful firmware catalog lookup inside Software Fix are not permission to copy its private service protocol. Third-party implementations that call undocumented endpoints, reuse private tokens, or imitate the official client are not an acceptable substitute for an official integration contract.

The official Motorola RSD service portal publishes LMST troubleshooting guidance that explicitly references `Connect BROM failed: STATUS_BROM_CMD_STARTCMD_FAIL` and `Preloader COM port not found` under phone flashing/recovery diagnostics. This is first-party evidence that Motorola's service tooling includes MediaTek BROM and Preloader communication paths. It corrects the earlier assumption that BROM was only a third-party path. The public guide does not expose the complete protocol, DA/authentication exchange, or a per-SKU recipe; it therefore does not by itself prove which exact recipe is enabled for XT2055-2.

## Project decision

1. Keep the current Linux/Windows Tauri application diagnostic-only until an official, documented authorization integration is available.
2. Build and test the desktop shell on Windows because the official Software Fix client is documented for Windows 10/11, not Linux.
3. Treat Motorola's official service ecosystem as the authority for recovery. Public end-user Software Fix guidance and the Motorola RSD/LMST service portal are distinct documentation surfaces: the latter explicitly documents BROM and Preloader service errors. The user must authenticate only through the official authorized client; this project must not collect credentials, intercept browser callbacks, extract tokens, or automate private service UI.
4. Before considering any write capability, verify in the official client whether the exact XT2055-2 device is supported and whether it offers a matching package for the device's country/channel and hardware code.
5. If official support is absent or ambiguous, stop. Do not fall back to undocumented service endpoints, MediaTek authentication bypasses, generic Scatter flashing, or forced Fastboot writes.
6. Any future integration must be based on a public vendor SDK/API or written authorization and must document the exact supported model, package provenance, authentication semantics, transport, failure behavior, and data-loss implications.

## Device-specific status

For this project, the known handset reports model SKU XT2055-2, codename `blackjack`, platform MT6765, and a locked bootloader. The investigated local package reports Scatter project `blackjack_64` and matching metadata, but it has no `flashfile.xml`. These observations are useful for read-only inventory only. They do not prove Software Fix catalog eligibility, Motorola authentication, or safe write compatibility.

No authentication request, firmware download from a vendor service, bootloader unlock, partition write, erase, or format is performed by the application.

## Safe manual eligibility check for XT2055-2

The desktop UI now directs the maintainer to verify catalog availability inside the official Software Fix client, without automating the client or making a service request from this application:

1. On Windows 10/11, install Software Fix only from the official Lenovo/Motorola download page.
2. Open **Rescue → Phones → Model Selection** and select the exact Moto G(8) Power Lite / XT2055-2 model if it is offered.
3. If the client requests HW Code, SIM count, or destination country, enter only values independently confirmed by the handset or authoritative documentation. The Android `dsds` property is not an official HW Code, and the maintainer's current physical location is not evidence of the phone's original sales country/channel.
4. Record only non-sensitive result fields: exact model, whether a matching ROM is offered, firmware build/version, HW Code, and country/channel shown by the official client.
5. Stop before **Download** or **Rescue** on the working handset. Do not share IMEI, serial number, account credentials, tokens, raw responses, or signed download URLs.

A catalog match is evidence of availability in that official client session only. It is not proof that the local ZIP has the same bytes, that its signature is trusted, that this application is authorized to write it, or that every partition operation is safe. The project remains read-only. A future write-capable design still requires a documented public vendor SDK/API or written authorization with explicit semantics; the official client's user-facing workflow cannot be treated as an API contract.

Official references:
- [Lenovo/Motorola Software Fix guide (Brazil)](https://support.lenovo.com/br/pt/solutions/ht102605)
- [Official Software Fix download](https://support.lenovo.com/us/en/downloads/DS101291)
- [Software Fix guide (English)](https://support.lenovo.com/us/en/solutions/ht102605)

## XT2055-2 recovery transport: official MediaTek BROM / Preloader path

Motorola first-party evidence: the official [Motorola RSD troubleshooting portal](https://rsd.motorola.com/cs/servlets/guides?action=viewAllGuides) documents LMST errors `Connect BROM failed: STATUS_BROM_CMD_STARTCMD_FAIL` and `Preloader COM port not found` in its phone software-flashing troubleshooting section. This establishes that Motorola's official service tooling uses BROM and Preloader communication paths for supported MTK service workflows. It is not merely a community-tool technique.

This first-party documentation does not publish the protocol or prove that every LMST recipe applies to every MTK phone. For the XT2055-2, the project direction is the official-authorized MediaTek BROM path, with Preloader treated as a distinct possible USB stage. Exact XT2055-2 recipe/eligibility still requires device-specific confirmation through the authorized service workflow.

Device-specific project constraint (maintainer-confirmed): ordinary bootloader Fastboot is not the firmware-update path for this XT2055-2. Keep Fastboot in this application only as a limited read-only identity/diagnostic transport; do not present a Fastboot write flow as a recovery solution.

The investigated package is a MediaTek MT6765 / EMMC Scatter package for project `blackjack_64`. Third-party device-specific material associates XT2055-2 Scatter packages in the QODS30.163-7-32 family with SP Flash Tool and a Download Agent. This is evidence of a community/service workflow, not proof of Motorola authorization, DA provenance, or safe compatibility for every package revision. It must not be used to infer a DA, bypass, or write recipe.

Device-specific USB evidence (community-reported, not vendor-authoritative): two independent XT2055-2 service reports record `VID:PID 0E8D:0003` and identify the target as MT6765; one explicitly labels the connection BROM. This is sufficient for a passive, provisional VID/PID stage label in this project, but not for cryptographic device attestation, an active protocol decision, or authorization. The generic AOSP `usb.ids` entry for `0E8D:0003` is stale/generic (`MT6227 phone`), while it identifies `0E8D:2000` as `MT65xx Preloader`. Accordingly, the observer labels `0E8D:0003` as `BootRomObserved` based on device-specific community evidence, `0E8D:2000` as `PreloaderObserved` based on AOSP mapping, and all other MediaTek PIDs as `Ambiguous`. This mapping does not initiate communication.

References for the narrow VID/PID observation: [XT2055-2 / MT6765 USB report (GSM-Forum)](https://forum.gsmhosting.com/vbb/f970/post-here-all-successfully-repaired-phones-ultimate-multi-tool-3307413/index512.html), [XT2055-2 BROM USB report (GSM-Forum)](https://forum.gsmhosting.com/vbb/f1110/motorola-xt2055-2-frp-solution-3026038/), [AOSP usb.ids](https://android.googlesource.com/platform/external/usb-ids/+/refs/heads/android17-release/usb.ids).

Keep these concepts separate:
- **BootROM (BROM):** the lowest-level MediaTek boot stage exposed by the SoC before normal Preloader execution. Its presence or USB enumeration alone does not authorize a session.
- **Preloader:** a subsequent platform boot stage; a device may expose a Preloader USB interface depending on power state and boot configuration.
- **Download Agent (DA):** a host-supplied component used by some MediaTek service flows after the initial handshake. The correct DA and any required authentication are device/vendor-specific; a Scatter file is not a DA and does not grant authorization.
- **Authentication / SLA / DAA / SBC:** security gates must remain enforced. This project will not bypass them, forge authorization material, extract private credentials/tokens, or substitute an untrusted DA.

Implementation direction:
1. Keep ADB and Fastboot discovery as separate read-only diagnostics. Fastboot must never be selected as the XT2055-2 firmware writer.
2. A separate passive MediaTek USB observer is now implemented with libusb enumeration. It reads only VID, PID, and interface descriptors; it does not open a device handle, claim an interface, read USB serial strings, or send control/bulk transfers. The public Android usb.ids source identifies `0E8D:2000` as `MT65xx Preloader`, so that exact pair is labeled Preloader. Two device-specific community reports identify `0E8D:0003` as BROM on XT2055-2 / MT6765; that pair is labeled `BootRomObserved` provisionally for passive display only. Other MediaTek VID devices remain `Ambiguous`. Do not send BROM sync, DA, auth, or memory commands.
3. The current UI reports no visible MediaTek VID device, `BootRomObserved` for `0E8D:0003`, `PreloaderObserved` for `0E8D:2000`, or `Ambiguous` for unmapped IDs. The BROM label is based on two community reports specific to XT2055-2 / MT6765 and is provisional, not vendor-authoritative. USB identity is an observation, not cryptographic device attestation.
4. Before any active handshake in this independent application, establish the permitted integration boundary for the official Motorola/authorized-service workflow and exact XT2055-2 variant, including approved host tool, DA provenance, authentication requirements, supported firmware/channel, and recovery/failure behavior. Do not reproduce private LMST internals.
5. Do not infer a partition write plan from `is_download`, Scatter addresses, file names, or `signature_frp`. The existing ZIP/Scatter parser remains inventory-only.
6. Keep all write operations disabled. The current package's `signature_frp` artifact is not validated and must never be sent to the device by this application.

Public third-party references are useful only as leads, not as authorization:
- [GETDroidTips: XT2055-2 QODS30.163-7-32 guide](https://www.getdroidtips.com/moto-g8-power-lite-android-10-update-confirmed/) describes SP Flash Tool, Scatter, and a DA for this model. Its guide also contains unsafe/unrelated claims; this project does not adopt its instructions.
- [Telecelula: XT2055-2 QOD30.163 package listing](https://www.telecelula.com.br/NEW/download_procurar.asp?id=48015) identifies a MediaTek Flash Tool package and associated files. This is a third-party catalog, not a Motorola source.

## Official references

- [Software Fix download and system requirements](https://support.lenovo.com/us/en/downloads/DS101291)
- [Software Fix user guide and recovery flows](https://support.lenovo.com/br/pt/solutions/ht102605-how-to-use-rescue-and-smart-assistant-lenovo-moto-smart-assistant-smart-device-with-android-system)
- [Motorola RSD official LMST troubleshooting portal — BROM and Preloader diagnostics](https://rsd.motorola.com/cs/servlets/guides?action=viewAllGuides)
- [Android Open Source Project `usb.ids` — MediaTek VID and MT65xx Preloader PID](https://android.googlesource.com/platform/external/usb-ids/+/refs/heads/android17-release/usb.ids)
- [Motorola help: install and set up RSA](https://help.motorola.com/hc/apps/service/rsa/58/en-us/CGT1908244451.html)
