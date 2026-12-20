#!/usr/bin/env python3
"""Adds a jar's classes to an APK as one more DEX file.

`rune android build` dexes only the app's own Kotlin and Rune's host, so
LiveKit's libwebrtc.jar (the Java half of libwebrtc: `livekit.org.webrtc.*`,
which its native code looks up through JNI) goes in here, after it. The APK
is rewritten without its signature; sign it again afterwards.

Usage: add_dex.py D8 ANDROID_JAR MIN_API JAR IN.apk OUT.apk
"""
import re
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path


def main() -> None:
    d8, android_jar, min_api, jar, source, target = sys.argv[1:]
    with tempfile.TemporaryDirectory() as work:
        subprocess.run(
            [d8, "--release", "--min-api", min_api, "--lib", android_jar, "--output", work, jar],
            check=True,
        )
        # d8 may split a big jar into several files; each takes the next number.
        added = sorted(Path(work).glob("classes*.dex"))
        with zipfile.ZipFile(source) as apk:
            taken = [
                int(m.group(1) or 1)
                for name in apk.namelist()
                if (m := re.fullmatch(r"classes(\d*)\.dex", name))
            ]
            number = max(taken, default=0) + 1
            with zipfile.ZipFile(target, "w", zipfile.ZIP_STORED) as out:
                for entry in apk.infolist():
                    if entry.filename.startswith("META-INF/"):
                        continue
                    out.writestr(entry, apk.read(entry.filename), entry.compress_type)
                for dex in added:
                    out.write(dex, f"classes{number}.dex")
                    number += 1


if __name__ == "__main__":
    main()
