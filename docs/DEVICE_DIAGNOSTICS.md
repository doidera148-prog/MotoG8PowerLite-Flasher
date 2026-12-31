# XT2055-2 diagnostic test procedure

## Scope

This procedure tests USB detection only. It does not unlock the bootloader, reboot the device, erase data, or write firmware.

## Prepare the phone

1. Keep the phone booted normally into Android.
2. Open Settings and enable Developer options by tapping Build number as required by the Android version.
3. In Developer options, enable USB debugging.
4. Connect the phone directly to the computer with a known data-capable USB cable.
5. Unlock the phone and accept the USB debugging authorization prompt. Only authorize a computer you trust.

Menu labels can vary by Android build. Do not enable OEM unlocking for this diagnostic test.

## Prepare the computer

Install Android SDK Platform-Tools from the official Android developer distribution. Ensure both `adb` and `fastboot` are available in PATH.

Open a terminal and run:

```text
adb version
adb devices -l
```

Expected result: one device with state `device`. If the state is `unauthorized`, unlock the phone and review the authorization prompt. If no device appears, check the cable, USB port, platform-tools installation, and the appropriate OS USB driver/udev configuration.

The Rust library runs this read-only enumeration command. Identity collection requires an explicitly selected ADB entry in the normal `device` state. Fastboot, unauthorized, offline, recovery, sideload, bootloader, and unknown states are rejected before any identity command is run.

## Capture identity manually (read-only)

The Rust library exposes a typed selection step followed by identity collection. The selected-device value retains a private serial, and the identity function does not accept a caller-provided serial, property name, or arbitrary shell command.

The library collects a fixed allowlist of identity and boot-state properties through individual `adb -s <serial> shell getprop <property>` invocations. The collection includes model/product/board identifiers, reported hardware SKU, build fingerprint, Android release/security patch, bootloader version, and OS-reported boot lock properties. It stops on command failure or timeout and preserves empty values as empty observations.

Use the manual commands below only when independently reproducing or checking the library's observations.

After ADB authorization, these read-only commands can collect useful evidence:

```text
adb shell getprop ro.product.model
adb shell getprop ro.product.device
adb shell getprop ro.product.name
adb shell getprop ro.build.fingerprint
adb shell getprop ro.build.version.release
adb shell getprop ro.build.version.sdk
adb shell getprop ro.build.version.security_patch
```

Save the output for the project maintainer, but redact the ADB serial number and any personal information before sharing publicly. Property values are device-reported observations, not cryptographic proof of hardware identity.

## Fastboot detection

Do not enter Fastboot solely for this initial ADB test. When a separate, intentional Fastboot test is planned, use the device's documented key combination or Android's supported reboot-to-bootloader flow. Then run only:

```text
fastboot devices
```

Do not run `fastboot flashing unlock`, `fastboot erase`, `fastboot format`, `fastboot flash`, or other write-capable commands.

## Report

Provide:

- Operating system and version.
- Output of `adb version`.
- Whether `adb devices -l` shows `device`, `unauthorized`, `offline`, or no device.
- The model, product, device, build fingerprint, Android release, SDK, and security patch properties above.
- Whether the computer is Windows or Linux and, if relevant, which USB driver/udev setup is in use.

Remove the serial number before posting logs publicly.
