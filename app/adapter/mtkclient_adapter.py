#!/usr/bin/env python3
"""Narrow, read-only health adapter for the pinned MTKClient installation.

This module intentionally does not import MTKClient internals, enumerate USB,
open serial ports, spawn shells, or invoke device operations.
"""
from __future__ import annotations

import argparse
import importlib.metadata
import importlib.util
import json
import sys
from typing import Any

EXPECTED_VERSION = "2.1.4"
DEPENDENCIES = {
    "pyusb": "usb",
    "pyserial": "serial",
    "pycryptodome": "Crypto",
    "colorama": "colorama",
    "pyside6": "PySide6",
    "mfusepy": "mfuse",
}


def inspect_installation() -> dict[str, Any]:
    try:
        distribution = importlib.metadata.distribution("mtkclient")
        installed_version = distribution.version
        distribution_error = None
    except importlib.metadata.PackageNotFoundError:
        installed_version = None
        distribution_error = "mtkclient distribution is not installed"

    dependencies = {
        package: importlib.util.find_spec(module) is not None
        for package, module in DEPENDENCIES.items()
    }
    missing = [name for name, present in dependencies.items() if not present]
    return {
        "schema_version": 1,
        "operation": "doctor",
        "adapter_version": "0.1.0",
        "expected_upstream_version": EXPECTED_VERSION,
        "installed_upstream_version": installed_version,
        "version_matches": installed_version == EXPECTED_VERSION,
        "distribution_error": distribution_error,
        "dependencies": dependencies,
        "missing_dependencies": missing,
        "device_io_performed": False,
        "limitations": [
            "No USB enumeration or device connection was attempted.",
            "No Preloader/BROM handshake was attempted.",
            "No DA, payload, memory, partition, erase, or write operation was invoked.",
            "Package presence does not establish XT2055-2 compatibility.",
        ],
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Read-only MTKClient installation diagnostics")
    parser.add_argument("operation", choices=("doctor",))
    args = parser.parse_args(argv)
    if args.operation != "doctor":
        parser.error("unsupported operation")
    result = inspect_installation()
    json.dump(result, sys.stdout, sort_keys=True)
    sys.stdout.write("\n")
    return 0 if result["version_matches"] and not result["missing_dependencies"] else 2


if __name__ == "__main__":
    raise SystemExit(main())
