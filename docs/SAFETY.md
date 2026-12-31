# Safety policy

## Current capability boundary

The project is diagnostic-only. No command that changes device state may be exposed or executed. This includes bootloader unlocking, flashing, partition writes, formatting, wiping, erasing, and rebooting into modes as part of a destructive workflow.

Read-only commands still require bounded execution time, captured exit status, output-size limits, and careful parsing.

## Device identity is mandatory

The product name alone is not a compatibility key. Before considering any future write workflow, the project must establish, from authoritative sources:

- Exact product/model identifiers and hardware variants.
- SoC and bootloader implementation relevant to the procedure.
- Region, carrier, and firmware channel distinctions.
- Bootloader lock state and any unlock eligibility constraints.
- Partition names, layout, slot behavior (if applicable), and image format.
- The exact firmware package provenance, version, and cryptographic hashes.
- A documented recovery path for interrupted or failed operations.

Unknown, conflicting, or incomplete identity data must fail closed.

## Command execution

- Never pass UI-provided command strings to a shell.
- Do not use `sh -c`, `bash -c`, PowerShell command concatenation, or `cmd /C`.
- Invoke only known ADB/Fastboot executables with argument vectors.
- Build arguments from typed operations and validated values.
- Use explicit executable discovery; do not silently download platform tools.
- Apply timeouts and output limits; terminate child processes on cancellation.
- Treat device output and firmware metadata as untrusted input.

## Firmware inspection

- Never execute scripts or binaries contained in a firmware package.
- Reject path traversal, absolute paths, drive-prefixed paths, backslash-based paths, and NUL-containing archive entry names.
- Bound archive size (8 GiB), entry count (20,000), individual expanded size (8 GiB), aggregate expanded size (16 GiB), and per-entry compression ratio (10,000:1).
- Hash and inspect through the same open file handle to reduce path-replacement inconsistencies.
- Compute cryptographic hashes and report them.
- A hash is meaningful for authenticity only when compared with a trustworthy, independently obtained reference.
- Do not commit proprietary firmware or device images to this repository.

## User consent and data loss

Any future destructive feature requires a separate design review. It must display the exact detected device identity, exact target images/partitions, expected data-loss consequences, and a clear cancellation path. No destructive action may be triggered by a generic “repair” or “continue” button.

The tool must never unlock a bootloader automatically. It must clearly warn that unlocking may wipe user data and may affect warranty or device security.

## Testing

- CI uses mocks and synthetic fixtures only.
- Tests must not issue write commands to physical devices.
- Transport tests must assert the exact executable and argument vector.
- Safety tests must prove that unknown variants and incomplete metadata are rejected.
- A successful build or unit test does not establish hardware compatibility.

## Reporting

Logs must include operation identifiers, timestamps, tool version, detected identity, and sanitized results. Never log secrets, authentication tokens, or unnecessary personal data.
