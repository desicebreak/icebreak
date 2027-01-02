#!/usr/bin/env python3
"""Gives an APK another app id, so that it installs beside Icebreak with data
of its own. The id is replaced in the compiled manifest, its content providers'
names with it, so the new one has to be as long as the old.

Usage: rename_app.py OLD NEW APK
"""
import os
import sys
import zipfile

MANIFEST = "AndroidManifest.xml"


def main() -> None:
    old, new, apk = sys.argv[1:]
    if len(old) != len(new):
        sys.exit(f"rename_app.py: {new} isn't as long as {old}")
    found = 0
    with zipfile.ZipFile(apk) as source, zipfile.ZipFile(f"{apk}.new", "w") as out:
        for entry in source.infolist():
            data = source.read(entry)
            if entry.filename == MANIFEST:
                for encoding in ("utf-16-le", "utf-8"):
                    was = old.encode(encoding)
                    found += data.count(was)
                    data = data.replace(was, new.encode(encoding))
            out.writestr(entry, data)
    if not found:
        sys.exit(f"rename_app.py: {old} isn't in {MANIFEST}")
    os.replace(f"{apk}.new", apk)


if __name__ == "__main__":
    main()
