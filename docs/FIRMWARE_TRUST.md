# Firmware trust and authenticity model

Status: research decision; read-only diagnostics only.

## Why the project does not yet claim Motorola authenticity

The current firmware inspector calculates a SHA-256 digest of the ZIP container, inventories entries, parses a bounded `flashfile.xml`, and can stream every supported payload to verify ZIP CRC-32 and declared expanded sizes. These checks detect certain forms of accidental corruption and provide stable identifiers for a local file. They do not identify who published the package.

In particular, none of the following is a trust anchor:

- A filename containing `user_SIGN`, `SIGN`, `SVC1`, a model number, or a build number.
- A matching Android build fingerprint or Blur version.
- A catalog record or screenshot from a third-party tool.
- A SHA-256 digest calculated by this application without comparison to a digest published through an independently authenticated Motorola channel.
- A ZIP CRC-32 value.

## Android signature mechanisms are not interchangeable

Android documents at least two relevant, distinct mechanisms:

1. **OTA package signing.** AOSP documents signed OTA ZIP packages and recovery-side verification against public certificates provisioned in the device's recovery/system trust store. This describes Android OTA installation; it does not prove that a Motorola factory-service ZIP containing `flashfile.xml` is an OTA package or follows that format.
2. **Android Verified Boot (AVB).** AOSP documents signed VBMeta structures containing descriptors and hashes/hashtrees for partitions. A bootloader verifies the signature and validates the signing key according to the device's configured root of trust. A VBMeta structure's embedded public key, by itself, is not proof that the key belongs to Motorola.

References:
- AOSP OTA signing: https://source.android.com/docs/core/ota/sign_builds
- AOSP Android Verified Boot: https://android.googlesource.com/platform/external/avb/+/android17-release/README.md

The project must not run OTA signature verification against a factory package unless package structure and format are positively identified. It must not treat a self-contained AVB signature as Motorola provenance without an independently trusted Motorola/device root key.

## Motorola selection and service provenance

Motorola's Software Fix support article states that Software Fix uses the phone's 15-digit IMEI to check model and carrier, then selects firmware. This is evidence about Motorola's selection workflow, not a public specification of its package-signature format or trust-key distribution.

Reference: https://motorola-global-en-uk--dev2.custhelp.com/app/answers/detail/a_id/175777

The project must not collect, log, store, or transmit the handset's IMEI to imitate this workflow. Any future model/channel compatibility implementation must use an authorized, documented interface and must not fabricate missing selection fields.

## Required evidence before implementing cryptographic verification

For this exact XT2055-2 / `blackjack` target, the project still needs:

- A firmware package obtained through a source whose authenticity can be independently established.
- The actual package structure and image inventory, inspected read-only.
- Authoritative documentation or an independently obtained trust anchor for the relevant Motorola package-signing mechanism.
- If AVB is present: the VBMeta image(s), the relevant descriptors, and a trusted public key/root-of-trust reference against which the signature can be validated.
- A documented relationship between the package's signing key, the handset's locked bootloader trust configuration, and the exact model/channel.
- Negative tests proving unknown keys, malformed signatures, unsupported formats, missing trust anchors, and mismatched target metadata fail closed.

Until these requirements are met, the application reports authenticity as **unknown / not verified**. It must never label a package "Motorola authentic", "official", or "safe to flash" based only on ZIP integrity, filenames, build fingerprints, or a signature that cannot be chained to a trusted key.

## Current implementation boundary

- SHA-256: archive identity only.
- ZIP CRC-32 and expanded-size checks: payload integrity only.
- `flashfile.xml`: untrusted package metadata only.
- Device build properties and Fastboot product: device-reported identity only.
- No signature verifier, firmware trust store, catalog downloader, IMEI handling, bootloader unlock, or write-capable device operation is implemented.

The device remains diagnostic-only. No device communication is required for offline firmware package inspection, and no flash operation is authorized by a successful integrity check.
