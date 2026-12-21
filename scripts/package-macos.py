#!/usr/bin/env python3
"""Writes into Icebreak.app's Resources folder what every release package holds
beside the program: the license, the dependencies' licenses and notices,
THIRD-PARTY.json, SOURCE.txt and BUILD.json, as scripts/package-windows.py
does for the Windows ZIP.

packaging/macos/package.sh runs it after building and before it signs the
bundle, because a signature seals the Resources folder. It runs under the
Python 3.9 that Xcode's command line tools provide."""

import argparse
import json
import os
import subprocess
from pathlib import Path

from release_package import ROOT, dependency_notices, digest

# The target whose dependency set the notices list; the other architecture's is
# the same crates.
TARGET = "x86_64-apple-darwin"
FEATURES = ["--no-default-features", "--features", "desktop,discord,fluxer,matrix,plugins"]
WEBRTC_TAG = "webrtc-51ef663"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--resources", type=Path, required=True, help="the bundle's Resources")
    parser.add_argument("--webrtc", type=Path, required=True, help="an unpacked libwebrtc archive")
    parser.add_argument(
        "--webrtc-sha256",
        nargs=2,
        metavar=("X64", "ARM64"),
        required=True,
        help="the SHA-256 of each architecture's libwebrtc archive",
    )
    parser.add_argument("--executable", type=Path, required=True, help="the universal program")
    parser.add_argument("--deployment-target", required=True)
    args = parser.parse_args()
    metadata = json.loads(
        subprocess.check_output(
            [
                "cargo",
                "metadata",
                "--locked",
                "--format-version",
                "1",
                "--filter-platform",
                TARGET,
                *FEATURES,
            ],
            cwd=ROOT,
            timeout=120,
        )
    )
    version = next(
        package["version"] for package in metadata["packages"] if package["name"] == "icebreak"
    )
    resources = args.resources
    resources.mkdir(parents=True, exist_ok=True)
    (resources / "LICENSE.txt").write_bytes((ROOT / "LICENSE").read_bytes())
    server = os.environ.get("GITHUB_SERVER_URL", "https://github.com")
    repository = os.environ.get("GITHUB_REPOSITORY", "icebreak/icebreak")
    (resources / "SOURCE.txt").write_text(
        f"The source code of this build of Icebreak {version} is published with it:\n\n"
        f"  {server}/{repository}/releases/tag/v{version}\n"
        f"  Icebreak-{version}-source.zip\n\n"
        f"and in the repository, {server}/{repository}. The licenses folder\n"
        "holds every dependency's own license and notices.\n",
        encoding="utf-8",
    )
    dependencies = dependency_notices(metadata, resources, resources / "licenses", args.webrtc)
    (resources / "THIRD-PARTY.json").write_text(
        json.dumps(dependencies, indent=2) + "\n", encoding="utf-8"
    )
    build = {
        "version": version,
        "target": "universal: x86_64-apple-darwin and aarch64-apple-darwin",
        "cargo_features": " ".join(FEATURES),
        "rustc": subprocess.check_output(["rustc", "--version"], text=True, timeout=10).strip(),
        "deployment_target": args.deployment_target,
        "ui_framework": "Rune, pinned in crates/icebreak-rune/Cargo.toml",
        "cargo_lock_sha256": digest(ROOT / "Cargo.lock"),
        "executable_sha256": digest(args.executable),
        "webrtc_tag": WEBRTC_TAG,
        "webrtc_archive_sha256": {
            "x64": args.webrtc_sha256[0],
            "arm64": args.webrtc_sha256[1],
        },
    }
    (resources / "BUILD.json").write_text(json.dumps(build, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
