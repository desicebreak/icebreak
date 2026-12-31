#!/usr/bin/env python3
"""Adds a program to an APK where Android lets an app start one: among its
native libraries, which it unpacks into the only folder of an app's that may
hold programs, and only if they're named like one.

Usage: add_program.py ABI PROGRAM NAME APK
"""
import sys
import zipfile
from pathlib import Path


def main() -> None:
    abi, program, name, apk = sys.argv[1:]
    with zipfile.ZipFile(apk, "a", zipfile.ZIP_DEFLATED) as out:
        out.writestr(f"lib/{abi}/lib{name}.so", Path(program).read_bytes())


if __name__ == "__main__":
    main()
