#!/usr/bin/env python3
"""Package the Windows executable, build inputs and dependency notices, as a
portable ZIP and an Inno Setup installer.

The Discord flavour is the release; the full one, with Matrix, goes out as a
separate preview. They install as the same app, so one replaces the other."""

import argparse
import json
import os
import shutil
import subprocess
import tempfile
import zipfile
from mmap import ACCESS_READ, mmap
from pathlib import Path

from release_package import (
    ROOT,
    WINDOWS_TARGETS,
    check_windows_executable,
    dependency_notices,
    digest,
    names_home,
    source_snapshot,
    update_checksums,
    zip_directory,
)

# Inno Setup's compiler, shared by native Windows and Wine builds.
INNO_SETUP_VERSION = "7.1.0"
INNO_SETUP_URL = (
    "https://github.com/jrsoftware/issrc/releases/download/is-7_1_0/"
    f"innosetup-{INNO_SETUP_VERSION}-x64.exe"
)
INNO_SETUP_SHA256 = "0362a383ed217d4c4239b5933866dd96d3eb2102737da92f80f6057a4b40df2f"
# Cargo features, the suffix of file names and release tag, and the name the
# installer shows, for each flavour scripts/build-windows builds.
FLAVOURS = {
    "discord": {
        "features": ["--no-default-features", "--features", "desktop,discord,plugins"],
        "suffix": "",
        "edition": None,
    },
    "full": {
        "features": ["--features", "matrix"],
        "suffix": "-full-preview",
        "edition": "full preview",
    },
}


def wine_environment(prefix):
    environment = dict(os.environ, WINEPREFIX=str(prefix), WINEDEBUG="-all")
    # The compiler is a console program; Wine opens no window for it.
    environment.pop("DISPLAY", None)
    environment.pop("WAYLAND_DISPLAY", None)
    return environment


def download_inno_setup(installer):
    if not installer.is_file() or digest(installer) != INNO_SETUP_SHA256:
        installer.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(
            [
                "curl",
                "--fail",
                "--location",
                "--silent",
                "--show-error",
                "--output",
                str(installer),
                INNO_SETUP_URL,
            ],
            check=True,
            timeout=600,
        )
        if digest(installer) != INNO_SETUP_SHA256:
            installer.unlink()
            raise SystemExit(f"{INNO_SETUP_URL} doesn't match its pinned SHA-256")


def inno_setup():
    """The Wine prefix holding Inno Setup, installed there on first use."""
    prefix = ROOT / ".local/windows/inno-setup" / INNO_SETUP_VERSION
    if (prefix / "drive_c/InnoSetup/ISCC.exe").is_file():
        return prefix
    installer = prefix.parent / f"innosetup-{INNO_SETUP_VERSION}-x64.exe"
    download_inno_setup(installer)
    # Wine makes the prefix first, with no display: made inside the private X
    # server below, its setup stalls (on this machine) and leaves the
    # 32-bit half (syswow64) empty, so no 32-bit program starts in it.
    subprocess.run(
        ["wine", "wineboot", "--init"],
        env=wine_environment(prefix),
        check=True,
        timeout=600,
    )
    subprocess.run(["wineserver", "-w"], env=wine_environment(prefix), check=True, timeout=300)
    # Its installer opens windows even when silent, so it gets a private X server.
    environment = dict(os.environ, WINEPREFIX=str(prefix), WINEDEBUG="-all")
    environment.pop("WAYLAND_DISPLAY", None)
    subprocess.run(
        [
            "xvfb-run",
            "--auto-servernum",
            "sh",
            "-c",
            'wine "$0" /VERYSILENT /SUPPRESSMSGBOXES /CURRENTUSER /NORESTART '
            '"/DIR=C:\\InnoSetup" /NOICONS && wineserver -w',
            str(installer),
        ],
        env=environment,
        check=True,
        timeout=600,
    )
    if not (prefix / "drive_c/InnoSetup/ISCC.exe").is_file():
        raise SystemExit(f"Inno Setup didn't install into {prefix}")
    return prefix


def compile_installer(package, version, flavour, output, iscc=None):
    """Compiles packaging/windows/icebreak.iss over the ZIP's files."""
    if iscc is None:
        environment = wine_environment(inno_setup())
        command = ["wine", "C:\\InnoSetup\\ISCC.exe"]
    else:
        environment = None
        command = [str(iscc)]

    def windows_path(path):
        if iscc is not None:
            return str(path)
        return subprocess.check_output(
            ["winepath", "-w", str(path)], env=environment, text=True, timeout=60
        ).strip()

    # The file's version resource takes only numbers, without a nightly's suffix.
    definitions = [
        f"/DAppVersion={version}",
        f"/DVersionNumber={version.split('-')[0]}",
        f"/DSourceDir={windows_path(package)}",
    ]
    if FLAVOURS[flavour]["edition"]:
        definitions += [
            f"/DEdition={FLAVOURS[flavour]['edition']}",
            f"/DFileSuffix={FLAVOURS[flavour]['suffix']}",
        ]
    license_path = ROOT / "LICENSE"
    if license_path.is_file():
        definitions.append(f"/DLicenseFile={windows_path(license_path)}")
    subprocess.run(
        [
            *command,
            "/Q",
            *definitions,
            f"/O{windows_path(output)}",
            windows_path(ROOT / "packaging/windows/icebreak.iss"),
        ],
        env=environment,
        check=True,
        timeout=1800,
    )
    if iscc is None:
        subprocess.run(["wineserver", "-w"], env=environment, check=True, timeout=120)
    return output / f"Icebreak-{version}{FLAVOURS[flavour]['suffix']}-windows-x64-setup.exe"


def package_installer_from_zip(archive_path, output, flavour):
    """Build the per-user installer from the x64 ZIP: on Windows with Inno Setup's own
    installer, unpacked into a temporary folder, elsewhere with Inno Setup under Wine."""
    with tempfile.TemporaryDirectory(prefix="icebreak-inno-") as temporary:
        temporary = Path(temporary)
        with zipfile.ZipFile(archive_path) as archive:
            archive.extractall(temporary)
        payload = temporary / archive_path.stem
        build = json.loads((payload / "BUILD.json").read_text(encoding="utf-8"))
        version = build["version"]
        expected = f"Icebreak-{version}{FLAVOURS[flavour]['suffix']}-windows-x64.zip"
        if build["target"] != WINDOWS_TARGETS["x64"] or archive_path.name != expected:
            raise SystemExit("Expected the x64 portable ZIP for this version and flavour")
        executable = payload / "icebreak.exe"
        check_windows_executable(executable, "x64")
        if digest(executable) != build["executable_sha256"]:
            raise SystemExit("Windows executable does not match BUILD.json")
        if os.name != "nt":
            output.mkdir(parents=True, exist_ok=True)
            destination = compile_installer(payload, version, flavour, output)
            update_checksums(output, [destination])
            print(f"Packaged {destination}")
            return
        installer = temporary / f"innosetup-{INNO_SETUP_VERSION}-x64.exe"
        download_inno_setup(installer)
        compiler_dir = temporary / "compiler"
        subprocess.run(
            [
                str(installer),
                "/SP-",
                "/VERYSILENT",
                "/SUPPRESSMSGBOXES",
                "/CURRENTUSER",
                "/PORTABLE=1",
                "/NORESTART",
                f"/DIR={compiler_dir}",
            ],
            check=True,
            timeout=600,
        )
        output.mkdir(parents=True, exist_ok=True)
        destination = compile_installer(payload, version, flavour, output, compiler_dir / "ISCC.exe")
    update_checksums(output, [destination])
    print(f"Packaged {destination}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    binary = parser.add_mutually_exclusive_group()
    binary.add_argument(
        "--exe", type=Path, help="default: target/<MSVC target>/release/icebreak.exe"
    )
    binary.add_argument(
        "--installer-from-zip",
        type=Path,
        help="build an x64 Setup EXE from the portable ZIP, on Windows or with Wine",
    )
    parser.add_argument(
        "--flavour",
        choices=FLAVOURS,
        default="discord",
        help="the features the executable was built with (default: discord)",
    )
    parser.add_argument("--output", type=Path, help="default: target/dist/FLAVOUR")
    parser.add_argument(
        "--no-installer", action="store_true", help="skip the x64 Inno Setup installer"
    )
    args = parser.parse_args()
    if args.installer_from_zip:
        if args.no_installer:
            parser.error("--installer-from-zip cannot be used with --no-installer")
        output = (args.output or args.installer_from_zip.parent).resolve()
        package_installer_from_zip(args.installer_from_zip, output, args.flavour)
        return
    arch = os.environ.get("ICEBREAK_WINDOWS_ARCH", "x64")
    target = WINDOWS_TARGETS[arch]
    flavour = FLAVOURS[args.flavour]
    output = args.output or ROOT / "target/dist" / args.flavour
    executable = (args.exe or ROOT / "target" / target / "release/icebreak.exe").resolve()
    newest_input = max(
        path.stat().st_mtime
        for path in [
            ROOT / "Cargo.toml",
            ROOT / "Cargo.lock",
            ROOT / "build.rs",
            *list((ROOT / "src").rglob("*.rs")),
            *list((ROOT / "crates").rglob("*")),
            *list((ROOT / "assets").rglob("*")),
            ROOT / "packaging/windows/icebreak.rc",
        ]
        # Screenshots and third-party notices ship separately.
        if not path.is_relative_to(ROOT / "assets/images")
        and not path.is_relative_to(ROOT / "assets/licenses")
        and path.is_file()
    )
    if executable.stat().st_mtime < newest_input:
        raise SystemExit(
            "Windows executable predates the current source; run scripts/build-windows first"
        )
    check_windows_executable(executable, arch)
    with executable.open("rb") as stream, mmap(stream.fileno(), 0, access=ACCESS_READ) as contents:
        if names_home(contents):
            raise SystemExit(
                f"{executable} names {Path.home()}; build it with scripts/build-windows"
            )
        # Both flavours build to the same path. The Matrix SDK's source paths tell them apart.
        if (contents.find(b"/matrix-rust-sdk-") >= 0) != (args.flavour == "full"):
            raise SystemExit(
                f"{executable} isn't the {args.flavour} flavour; "
                f"run scripts/build-windows {args.flavour}"
            )
    # Only the packages this flavour's features build.
    metadata = json.loads(
        subprocess.check_output(
            [
                "cargo",
                "metadata",
                "--locked",
                "--format-version",
                "1",
                "--filter-platform",
                target,
                *flavour["features"],
            ],
            cwd=ROOT,
            timeout=30,
        )
    )
    version = next(
        package["version"] for package in metadata["packages"] if package["name"] == "icebreak"
    )
    output.mkdir(parents=True, exist_ok=True)
    base = f"Icebreak-{version}{flavour['suffix']}"
    archive_path = output / f"{base}-windows-{arch}.zip"
    source_path = output / f"{base}-source.zip"
    with tempfile.TemporaryDirectory(prefix="icebreak-windows-package-") as temporary:
        temporary = Path(temporary)
        rtc = source_snapshot(metadata, base, temporary, source_path)

        package = temporary / archive_path.stem
        package.mkdir()
        shutil.copy2(executable, package / "icebreak.exe")
        # The plugin system's helper: the app starts it, and a package without
        # it has the feature and nothing to run a plugin with.
        # Every flavour has the plugins feature, so a package without its
        # helper would ship a Plugins page that says plugins can't run.
        helper = executable.with_name("icebreak-plugins.exe")
        if not helper.is_file():
            raise SystemExit(f"{helper} is missing; build the workspace's default members, not only icebreak")
        shutil.copy2(helper, package / "icebreak-plugins.exe")
        shutil.copy2(ROOT / "LICENSE", package / "LICENSE.txt")
        # The source snapshot goes beside the packages, on the release page,
        # rather than into every install; SOURCE.txt says where.
        source_url = (
            f"https://github.com/desicebreak/icebreak/releases/tag/v{version}{flavour['suffix']}"
        )
        (package / "SOURCE.txt").write_text(
            f"The source code of this build of Icebreak {version}"
            + (
                ", with the exact source of\nthe libraries it includes under the AGPL,"
                if rtc
                else ""
            )
            + " is published with it:\n\n"
            f"  {source_url}\n  {source_path.name}, SHA-256 in BUILD.json\n\n"
            "and in the repository, https://github.com/desicebreak/icebreak. The licenses folder\n"
            "holds every dependency's own license and notices.\n",
            encoding="utf-8",
            newline="\r\n",
        )
        if args.flavour == "discord":
            first_steps = (
                "3. Link your Discord account: Icebreak shows a QR code, which Discord on\n"
                "   your phone scans (Settings, Scan QR Code). Discord doesn't allow apps\n"
                "   like Icebreak on personal accounts; linking puts your account at some\n"
                "   risk of being suspended.\n"
                "4. Open a channel, or a voice channel to talk.\n\n"
                "No account or saved session is included.\n"
            )
            secrets = "password or Discord token"
        else:
            first_steps = (
                "3. Sign in with your Matrix account; the homeserver is editable.\n"
                "   Or link Discord, which shows a QR code for Discord on your phone.\n"
                "4. Open a room, or a voice channel to talk.\n\n"
                "Passwords, recovery keys and saved sessions are not included.\n"
            )
            secrets = "password or recovery key"
        edition = f" ({flavour['edition']})" if flavour["edition"] else ""
        renderer_note = (
            "Icebreak draws on the processor unless Settings > Advanced > Render with\n"
            "the GPU is on. If the GPU cannot start, Icebreak restarts on the processor\n"
            "and turns the setting off. run-icebreak.cmd --renderer software or\n"
            "--renderer gpu picks one for one start.\n\n"
        )
        (package / "README.txt").write_text(
            f"Icebreak{edition} for Windows 10/11 ({arch})\n\n"
            "1. Extract the entire ZIP to a folder.\n"
            "2. Double-click icebreak.exe.\n"
            + first_steps
            + "No Rust, Visual Studio, or separate app installation is required.\n"
            "Icebreak writes diagnostics to icebreak.log in its data folder,\n"
            "%LOCALAPPDATA%\\Icebreak\\Icebreak\\data, or to the console run-icebreak.cmd opens.\n"
            "Windows stores session secrets in Credential Manager and app data\n"
            "under your Windows user profile. Keep the first verified session.\n\n"
            "Voice: select a voice channel and Join voice; the gear chooses devices.\n"
            "Use headphones for the first two-machine audio test.\n"
            "If anything fails, record the error text, Windows version, GPU and\n"
            f"audio device model. Never send your {secrets} in logs.\n\n"
            "If Icebreak closes immediately, run run-icebreak.cmd to keep its error visible.\n\n"
            + renderer_note
            + "Icebreak is free software under the GNU General Public License, version 3\n"
            "or later, in LICENSE.txt. Dependency notices and original licenses are\n"
            "included; SOURCE.txt says where this build's source code is published.\n",
            encoding="utf-8",
        )
        (package / "run-icebreak.cmd").write_text(
            '@echo off\ncd /d "%~dp0"\nicebreak.exe %*\n'
            "if errorlevel 1 (\n  echo Icebreak exited with an error.\n  pause\n)\n",
            encoding="utf-8",
            newline="\r\n",
        )
        dependencies = dependency_notices(
            metadata, package, package / "licenses", Path(os.environ["LK_CUSTOM_WEBRTC"])
        )
        (package / "THIRD-PARTY.json").write_text(
            json.dumps(dependencies, indent=2) + "\n", encoding="utf-8"
        )
        build = {
            "version": version,
            "flavour": args.flavour,
            "target": target,
            "cargo_features": " ".join(flavour["features"]) or "default",
            "rustc": subprocess.check_output(["rustc", "--version"], text=True, timeout=10).strip(),
            "cargo_xwin": subprocess.check_output(
                ["cargo", "xwin", "--version"], text=True, timeout=10
            ).strip(),
            "ui_framework": "Rune, at the revision in crates/icebreak-rune/Cargo.toml",
            "renderer_default": "gpu, with the CPU painter where none starts",
            "renderers": "gpu, cpu (Settings: Render with the GPU)",
            "cargo_lock_sha256": digest(ROOT / "Cargo.lock"),
            "executable_sha256": digest(executable),
            "source_archive_sha256": digest(source_path),
            "webrtc_tag": "webrtc-51ef663",
            "webrtc_archive_sha256": os.environ["ICEBREAK_WEBRTC_ARCHIVE_HASH"],
        }
        if rtc:
            build["homeserver_default"] = "https://matrix.org"
        (package / "BUILD.json").write_text(json.dumps(build, indent=2) + "\n", encoding="utf-8")
        zip_directory(package, archive_path)
        installer_path = None
        if arch == "x64" and not args.no_installer:
            installer_path = compile_installer(package, version, args.flavour, output.resolve())
    artifacts = [archive_path, source_path, *([installer_path] if installer_path else [])]
    hashes = update_checksums(output, artifacts)
    print(f"Packaged {archive_path} ({archive_path.stat().st_size / 1024 / 1024:.1f} MiB)")
    if installer_path:
        print(
            f"Installer: {installer_path} ({installer_path.stat().st_size / 1024 / 1024:.1f} MiB)"
        )
    print(f"Source snapshot: {source_path}")
    print(f"Checksums: {hashes}")


if __name__ == "__main__":
    main()
