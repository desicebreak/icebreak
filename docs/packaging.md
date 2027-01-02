# Packaging and releases

How the Linux, Windows, macOS, [Android and iOS](#android-and-ios) releases are
made and published. Building and checking Icebreak for development is in
[building](building.md).

## The plugin helper

Every release has the plugins feature, and plugins run in `icebreak-plugins`, a
binary of its own that Icebreak looks for beside its own executable (or where
`ICEBREAK_PLUGINS` says). A package with only `icebreak` starts, and its Plugins
page says plugins can't run. Each package ships it: the AppImage copies it into
`usr/bin` beside the app (`nix/appimage.nix`), `nix/package.nix` installs and
wraps it, the PKGBUILD installs it into `/usr/bin`, and
`scripts/package-windows.py` puts `icebreak-plugins.exe` beside `icebreak.exe`,
refusing to make a package without it. In the APK it is
`libicebreak_plugins.so`, among the native libraries, the one place Android lets
an app start a program from ([building](building.md#android)); the iOS app has
no plugins, since iOS lets an app start no process. A plain `cargo build` at the root builds
it, as the workspace's default members include `crates/icebreak-plugin-host`.

## Linux AppImage

`scripts/build-appimage` makes the Linux release in `target/dist/linux`, for
the architecture of the machine it runs on: Nix builds natively, and
`scripts/package-linux.py` names the file after `uname -m` and runs it to
check it. So the x86_64 AppImage needs an x86_64 Linux machine with Nix, and
the aarch64 one an aarch64 Linux machine with Nix. Each build produces
`Icebreak-VERSION-ARCH.AppImage`, its `.zsync` file, the source snapshot and
`SHA256SUMS.txt`. AppImageUpdate and managers such as Gear Lever use the
runtime's architecture-specific update information,
`gh-releases-zsync|desicebreak|icebreak|latest|Icebreak-*-ARCH.AppImage.zsync`.
The first build compiles every dependency in the Nix sandbox; packing takes
about 10 seconds after that.

`nix/package.nix` builds the default three-network release binary.

`nix/appimage.nix` puts the binary in an AppDir with the desktop file, the icons and
the AppStream metainfo, `packaging/linux/io.github.desicebreak.Icebreak.metainfo.xml`.
It sets the binary's interpreter to `/lib64/ld-linux-x86-64.so.2` on x86_64 or
`/lib/ld-linux-aarch64.so.1` on aarch64, and removes Nix's RUNPATH so the binary
runs on the host's loader, glibc and libstdc++, as
one built on a distribution would. That's what lets the host's GPU driver,
Mesa or NVIDIA's, load into it: a driver needs the glibc it was built for, and
NVIDIA's must match the kernel module, so neither can come in the AppImage.
The AppDir bundles libvpx, dav1d, libyuv and its JPEG dependency alongside
the binary. FFmpeg is statically linked. The host supplies GLib, PulseAudio,
ALSA, PipeWire and libva, including libva-drm; FFmpeg's one call newer than
Ubuntu 24.04's libva is a weak reference
(`nix/vaapi-map-buffer-weak.patch`). EGL, Vulkan, Wayland and X11 are loaded
at runtime.

The derivation fails if the binary links anything else, or asks for a glibc
newer than 2.39 or a libstdc++ newer than GCC 14's. That covers Ubuntu 24.04,
Fedora 40, Debian 13 and anything newer. The release build links the
compatibility versions (`GLIBC_2.2.5` on x86_64, `GLIBC_2.17` on aarch64) of
the libm functions whose defaults changed in glibc 2.43 and 2.44, including
`remainderf` on aarch64. If a build exceeds a version limit, the log lists the
symbols that require the newest version.
Raise the floors in `nix/appimage.nix` only knowing which distributions that
drops. Older ones, such as Ubuntu 22.04, would need a build against their own
glibc.

`scripts/package-linux.py`, which runs in the development shell, with
squashfs-tools and zsync added from the shell's nixpkgs, adds the
licenses and notices, `THIRD-PARTY.json`, `SOURCE.txt` and `BUILD.json` to
`usr/share/doc/icebreak`, as the Windows package has them, through the helpers
in `scripts/release_package.py` that both packaging scripts use. Then it
packs the AppDir with mksquashfs
(zstd level 19, 1 MiB blocks, fixed owners and times, so the same AppDir packs
to the same file) behind AppImage's official type-2 runtime, pinned by hash.
The runtime is static: it mounts the image with FUSE 3's `fusermount3` and
needs no libfuse, and `--appimage-extract-and-run` runs it without FUSE at all.
The flake sees only the files Git tracks, so add a new file under `nix/` or
`packaging/` before building.

Screen sharing hasn't been tried from the AppImage, and nobody has run the
aarch64 AppImage yet: stable releases build it, and nightlies don't.

## Windows ZIPs and installer

On x86_64 Linux, the Windows Nix shells cross-build with MSVC's files: `#windows`
for x64 and `#windows-arm64` for ARM64, each with its own WebRTC archive.

```sh
nix develop path:./nix#windows --command scripts/build-windows discord
nix develop path:./nix#windows-arm64 --command scripts/build-windows discord
```

`target/dist/discord` then holds `Icebreak-VERSION-windows-x64.zip`, the
per-user installer `Icebreak-VERSION-windows-x64-setup.exe`, and
`Icebreak-VERSION-windows-arm64.zip`. There's no ARM64 installer: Inno Setup
runs under Wine only in the x64 shell, and the ARM64 ZIP is portable only.
Without `discord` the script builds the full preview, the default build with
Fluxer and Matrix too, whose files land in `target/dist/full` with
`-full-preview` in their names. The [Windows guide](windows-beta.md) has the
rest.

`scripts/package-windows.py --installer-from-zip ZIP` makes the same installer
from the x64 ZIP: under Wine on Linux, which is how the nightly makes it, or on
Windows with Inno Setup's own installer, pinned by SHA-256, unpacked into a
temporary folder.

## macOS app

`packaging/macos/package.sh` makes `Icebreak-VERSION-macos-universal.zip` in
`target/dist/macos`, on a Mac with Xcode, Rust, [nasm](https://www.nasm.us/)
(`$NASM`, for x264's x86-64 assembly) and `protoc` (`$PROTOC`). It builds the
release for `x86_64-apple-darwin` and `aarch64-apple-darwin` (either Mac builds
both, since Apple's SDK is universal), joins each program with `lipo` and puts
them in `Icebreak.app`:

- `Contents/MacOS/icebreak` and `icebreak-plugins`, the [plugin
  helper](#the-plugin-helper) the app looks for beside itself.
- `Info.plist`: the bundle id `io.github.desicebreak.Icebreak`, the version (the
  short one without the nightly part, as macOS wants numbers), the
  `icebreak:` link scheme, macOS 13 as the oldest system, and the microphone
  and camera descriptions macOS shows when a call first asks.
- `Resources/Icebreak.icns`, drawn from `assets/icons/app/icon.svg` by
  `scripts/make-macos-icon`; run it after changing the icon.
- `Resources/` also holds what the Windows ZIP holds beside the program: the
  license, the dependencies' licenses and notices, `THIRD-PARTY.json`,
  `SOURCE.txt` and `BUILD.json`, written by `scripts/package-macos.py` through
  the helpers the other packages use (`scripts/release_package.py`, which also
  runs under the Python 3.9 of Xcode's tools).

libwebrtc comes from the same prebuilt archives as on the other systems, the
release tagged `webrtc-51ef663` of LiveKit's rust-sdks (`webrtc-mac-x64-release`
and `webrtc-mac-arm64-release`), checked against the hashes in `package.sh`
before the build links them. `scripts/release-env` keeps the home folder out of
the binaries, as it does on Windows.

The app is signed ad hoc, with `codesign --sign -`: Apple silicon won't run
arm64 code without any signature, but there is no Developer ID, so the app isn't
notarized. A browser marks a downloaded ZIP as quarantined, and macOS then
says the app is damaged or from an unidentified developer. To open it, unzip it,
move `Icebreak.app` to Applications and run

```sh
xattr -dr com.apple.quarantine /Applications/Icebreak.app
```

once, or try to open it and allow it in System Settings, Privacy & Security,
Open Anyway. A copy built on the same Mac isn't quarantined.

`package.sh` ends by starting the x86_64 slice with `--smoke-test`. The arm64
slice has never run: the CI Mac is an Intel VM without a GPU, and nobody has
run either slice on a real Mac with a screen, so what the window draws on Metal,
voice and screen sharing are untested.

The code for the desktop integrations is Linux's and Windows's, and macOS
has stand-ins that do nothing: no tray icon, notifications, starting at login,
global keybinds (they work while the window has focus), pasted pictures,
following files dragged over the window or handling of `discord:` links, and
the `icebreak:` scheme starts the app without passing the link to it. The
window's move to Rune will give macOS its own shell for these, so they are not
built separately. The Discord token goes in the macOS Keychain, through
`keyring`.

## Speech on Linux

Speak Message needs Speech Dispatcher (`speech-dispatcher`, with a synthesizer
such as eSpeak NG) on the machine. Icebreak links none of it and talks to its
socket, so no package depends on it: the Arch packages name it as optional,
and the AppImage uses the host's. Without it a notice says speech isn't
available.

## Arch Linux packages

`packaging/arch/PKGBUILD` builds the default three-network release from source with
Arch's toolchain, as `nix/package.nix` builds it: `cd packaging/arch && makepkg
-si`. It clones the tag of its `pkgver`, which `scripts/set-version` sets to a
stable version, so run `scripts/set-version 0.2.0` before committing and
tagging `v0.2.0`. The tag's commit holds the PKGBUILD, which can't hold its own
checksum, so that source has none.
It links Arch's FFmpeg, which lacks `nix/vaapi-bitrate-without-idr.patch`: a
share encoded on VA-API keeps the bitrate it started with.
Nothing builds this PKGBUILD automatically: build it in a clean
`archlinux:base-devel` container before a release, about 6 minutes from cold.

The releases carry a package of their own binary instead. `scripts/package-arch`,
run after `scripts/build-appimage`, packs the AppImage's binary, desktop file,
icon, metainfo and notices into `icebreak-VERSION-1-x86_64.pkg.tar.zst` beside
it, through `packaging/arch/release.PKGBUILD`, and adds it to
`SHA256SUMS.txt`. It's the AppImage's binary, which runs on the host's loader
and libraries, so the two packages can't differ. The script runs makepkg in an
`archlinux:base-devel` container with Docker, then installs the package there
and runs `icebreak --smoke-test`, in about 20 seconds. A nightly's version
becomes `0.2.0nightly.20261020.5`, which pacman sorts after 0.1.0 and before
0.2.0, as SemVer sorts the nightly; with a dot before `nightly`, pacman would
sort it after 0.2.0. `sudo pacman -U` installs the file or its link; there's no
repository, so `pacman -Syu` doesn't update it.

## Stable releases

A stable release is built on the maintainer's own machines, not on GitHub.
After `scripts/set-version VERSION` and the release's commit, from that commit:

- On x86_64 Linux with Nix: `scripts/build-appimage` and
  `scripts/package-arch`, then `scripts/build-windows discord` in both Windows
  shells ([above](#windows-zips-and-installer)), whose unsuffixed files are the
  ones installed copies update to. That makes the x86_64 AppImage and
  its `.zsync` file, the Arch package, both Windows ZIPs and the x64
  installer. No Windows machine is needed.
- On an aarch64 Linux machine with Nix: `scripts/build-appimage`, for the
  aarch64 AppImage and its `.zsync` file. This is the one file that needs ARM64
  hardware; the ARM64 Windows ZIP is cross-built with the rest.

A release can go out without the aarch64 AppImage. Then an aarch64 AppImage
can't update to it: About says there's no AppImage for this version, and
AppImageUpdate finds no `.zsync` file. The ARM64 builds have had no run on
ARM64 hardware; try them on a real ARM64 PC before the first stable release
that carries them.

The [phone files](#android-and-ios) come from the Phone builds workflow, run on
the release's tag once its draft exists; download the APK, the IPA and
`altstore.json` from the draft.

Put every build's packages in one clean directory, without the builds' own
`SHA256SUMS.txt` files. Each build zips the same source snapshot, so `cmp` the
`Icebreak-VERSION-source.zip` files and keep one.
In that directory run `sha256sum -- * > SHA256SUMS.txt`, then sign it
([Signing releases](#signing-releases)).

## Nightly releases

Stable releases are built locally, but a nightly builds on GitHub whenever
someone pushes to the `nightly` branch (`git push origin main:nightly`), or
from Actions, Nightly, Run workflow. A newer push supersedes a nightly still
building. `.github/workflows/nightly.yml` names it after the next minor
version, the day (UTC) and the workflow's run number, such as
`v0.2.0-nightly.20261020.5`, and titles it as the stable releases are, with the
commit: `Icebreak 0.2.0-nightly.20261020.5 (396abe2)`. The run number puts two
nightlies of one day in order, as a commit hash wouldn't, and gives a second
run on one commit a tag of its own. A first job works the version out, so
that every build has the same one, and `scripts/set-version` writes it into
`Cargo.toml` and `Cargo.lock` before each build, so the app reports it and the
packages and `SOURCE.txt` name it. It is the `nightly` branch's own commit
that builds, whatever `main` holds.

Every job runs on the self-hosted runners, each in a fresh VM that nothing
survives (so there are no caches), and none on GitHub's. The repository's
Actions policy allows only actions from the repository itself, so the workflow
has no `uses:` at all. A step with plain `git` checks the commit out, and the
jobs hand their files to one another through the release: `version` opens a
draft pre-release, each build uploads its own files to it with `gh`
(`scripts/ci-upload`, which retries), and `release` collects them. The builds
are:

| Job | Runs on | Makes |
| --- | --- | --- |
| `version` | self-hosted Linux | the version, and the draft pre-release the others upload to; deletes the drafts of earlier cancelled runs |
| `linux-x86_64` | self-hosted Linux, Nix | `scripts/build-appimage`: the x86_64 AppImage and its `.zsync`, the source snapshot; `scripts/package-arch`: the Arch package, in an `archlinux:base-devel` container. The AppImage is started with `--smoke-test` in an Ubuntu 24.04 container, which has the GLib and PulseAudio libraries the NixOS guest lacks and the glibc the AppImage is built for |
| `windows` (x64, ARM64) | self-hosted Linux, Nix | `scripts/build-windows` in the x64 and ARM64 Windows shells, with cargo-xwin's MSVC files downloaded each time: the ZIPs. The crates are fetched first, as packaging gives `cargo metadata` 30 seconds. The x64 ZIP is started with `--smoke-test` under Wine (`scripts/smoke-windows-wine`), then Inno Setup under Wine makes the x64 Setup EXE from it (`--installer-from-zip`), which is installed in a Wine prefix and its `icebreak.exe` started |
| `macos` | self-hosted macOS (an Intel VM) | `packaging/macos/package.sh` ([macOS app](#macos-app)); two release builds in a row, about four hours |
| `phones` | both (`.github/workflows/phones.yml`) | the arm64 APK and the IPA ([Android and iOS](#android-and-ios)) |
| `release` | self-hosted Linux | `scripts/ci-publish-nightly`: publishes what built |

The self-hosted pools are `ci-icebreak-x64` (Linux; three at a time) and
`ci-icebreak-macos-x64` (macOS; one at a time). They run only workflows a
maintainer pushed: a push to `nightly` or a manual run, not a pull request. On
Linux the job's `PATH` leaves out Nix's, so each job adds it, and gets `gh`
from Nixpkgs; the Mac has no Nix, so the job downloads a pinned `gh` release,
checked by hash, as it does `nasm` and `protoc`. Nix reads GitHub with the
job's token, so that the runners, which share an address, don't hit its limit.

`scripts/ci-publish-nightly` publishes whatever built, so one broken target
doesn't hold back the others, and the notes name each target that is missing.
A target is published only if every file it should have arrived, so a job that
failed in the middle of its upload leaves nothing half there. The Setup EXE is
a target of its own, since a failure under Wine leaves the ZIP useful. The
script checks that every build zipped the same source snapshot (each zips it
with the commit's time on every file, so they make the same file; each build
uploads it as `ci-source-LABEL.zip`), publishes one as
`Icebreak-VERSION-source.zip`, and adds `SHA256SUMS.txt` and the notes. The
release is a prerelease on that commit, a draft until every file is up. The
notes list the commits since the previous nightly, or the latest release, each
with its author's GitHub account: features and fixes by their Conventional
Commit type, the rest folded away (`.github/nightly-notes.jq`). Only the newest
14 nightly prereleases stay, with their tags (`KEEP_NIGHTLIES`); older ones,
and drafts of cancelled runs, are deleted. A prerelease is never `latest`, so
the AppImage's update information leaves stable installs on stable releases,
and takes a nightly AppImage to the latest stable release, not the next
nightly.

**Nightlies are not signed.** The workflow makes `SHA256SUMS.txt` but no
`SHA256SUMS.txt.minisig`, so Update and restart installs none of them
([Signing releases](#signing-releases)): About shows the release and says why
it can't install it. Download a nightly from its release page instead, and
check it against `SHA256SUMS.txt`.

What a nightly leaves out:

- **The aarch64 AppImage.** The runners are x86-64. The flake can cross-compile
  it (`pkgsCross.aarch64-multiplatform` builds the same `nix/package.nix`), but
  the cross build takes every library the app links with it, and a GCC cross
  compiler with Fortran and Boost on the way: some 300 derivations that the
  Nix binary cache doesn't have, and that a VM that starts empty would build
  every night. Cross-building in an Ubuntu 24.04 container with
  `gcc-aarch64-linux-gnu` and the arm64 libraries would be cheaper, but it needs
  a second AppDir assembly beside `nix/appimage.nix`, which nobody has
  written. Stable releases build it on an ARM64 machine.
- **A Windows ARM64 start.** Nothing here runs ARM64 Windows, so that ZIP is
  built and not started. The x64 builds are started under Wine, not on Windows.

What the repository needs for it: the `nightly` branch, the runner pools
registered to the repository with the labels above, and Actions allowed to
create releases (the `contents: write` the jobs ask for; the repository's
default token permission can stay read). It uses no environment, and no
secrets but the Android signing key's ([Android and iOS](#android-and-ios)).

## Android and iOS

Each release carries two phone files, built by `.github/workflows/phones.yml`,
which the Nightly workflow calls and which a maintainer runs on a stable
release's tag:

| File | What it is |
| --- | --- |
| `Icebreak-VERSION-android-arm64.apk` | the app for 64-bit ARM phones, Android 8 and later, signed with the release key |
| `Icebreak-VERSION-ios-arm64.ipa` | the app for iPhone and iPad, iOS 15 and later, unsigned: [AltStore](https://altstore.io) or SideStore signs it with the person's own Apple account |

The names don't change from one release to the next but for the version, so a
filter such as `android-arm64\.apk$` finds the APK. `SHA256SUMS.txt` lists
both, like every other file. There is no store, no TestFlight and no paid Apple
account. An iOS app signed with a free account runs for seven days before
AltStore has to sign it again, and has no push notifications.

### Versions

Both report Cargo.toml's version, as the desktop does. Their build number
(Android's `versionCode`, iOS's `CFBundleVersion`) is the commit's time in
seconds since 2020-01-01 00:00 UTC (`scripts/phone-version`), so it rises with
every commit, across nightlies and stable releases alike, and two builds of one
commit have the same one. Android installs a build over another only if its
`versionCode` is not lower, so a build of an older commit doesn't install over
a newer one. The number fits `versionCode`'s limit of 2,100,000,000 until 2086.
A build outside a Git checkout takes `ICEBREAK_VERSION_CODE`, and without it is
`1`, which a release-signed build refuses.

### The Android signing key

Android installs an update only if the same key signed it, so one key signs
every release's APK for good. **Losing it means every install has to be
removed, with its data, before a newer build installs.** Keep the keystore and
its password backed up, offline and apart from GitHub.

`scripts/build-android` takes it from the environment alone
(`ICEBREAK_ANDROID_KEYSTORE`, a path, and
`ICEBREAK_ANDROID_KEYSTORE_PASSWORD`; `ICEBREAK_ANDROID_KEY_ALIAS` if it isn't
`icebreak`, and `ICEBREAK_ANDROID_KEY_PASSWORD` if it differs), takes the
variables out of the environment before compiling, and hands the passwords to
`apksigner` through it, never on a command line. Without the keystore it signs
with a debug key, as for development. A `--test` build is debuggable and always
gets the debug key.

Once, to make the key and give it to the workflows:

```sh
mkdir -p ~/.android-keys && chmod 700 ~/.android-keys
# Asks for the password; a PKCS12 keystore's key shares it.
nix shell nixpkgs#jdk -c keytool -genkeypair -storetype PKCS12 \
  -keystore ~/.android-keys/icebreak-release.keystore -alias icebreak \
  -keyalg RSA -keysize 4096 -validity 10000 -dname CN=Icebreak

base64 -w0 ~/.android-keys/icebreak-release.keystore |
  gh secret set ANDROID_KEYSTORE_BASE64 --repo desicebreak/icebreak
gh secret set ANDROID_KEYSTORE_PASSWORD --repo desicebreak/icebreak   # asks
gh secret set ANDROID_KEY_ALIAS --repo desicebreak/icebreak --body icebreak

# The certificate's fingerprint, which the builds check; commit the file.
nix shell nixpkgs#jdk -c keytool -list -v -alias icebreak \
  -keystore ~/.android-keys/icebreak-release.keystore |
  sed -n 's/^.*SHA256: //p' > packaging/keys/android.sha256
```

With `packaging/keys/android.sha256` committed, an APK signed by any other key
is refused, so a wrong secret can't publish a build nothing updates to. Without
the `ANDROID_KEYSTORE_BASE64` secret, the workflow builds the APK and doesn't
attach it.

A stable release's phone files, after its draft release exists:

```sh
gh workflow run phones.yml --repo desicebreak/icebreak --ref vVERSION
gh release download vVERSION --repo desicebreak/icebreak \
  --pattern '*.apk' --pattern '*.ipa' --pattern altstore.json
```

### Installing and updating

**Android.** Download the APK from the release, or add
`https://github.com/desicebreak/icebreak` to
[Obtainium](https://obtainium.imranr.dev): filter APKs with
`android-arm64\.apk$`, and turn on prereleases to follow the nightlies. The
repository keeps the newest 14 nightlies, and a nightly whose Android build
failed has no APK.

**iOS.** Open the IPA with AltStore or SideStore, or add a source there, which
also brings updates: `scripts/altstore-source` writes it from the IPA.

- Stable releases:
  `https://github.com/desicebreak/icebreak/releases/latest/download/altstore.json`
- Nightlies:
  `https://github.com/desicebreak/icebreak/releases/download/altstore/nightly.json`,
  which `scripts/ci-publish-nightly` replaces on each nightly, in a prerelease
  tagged `altstore` that holds nothing else.

**In the app.** About on a phone says whether a newer release is out and opens
its page ([Newer releases](#newer-releases)). Nothing downloads or installs,
and the app asks for no permission to. A copy Obtainium installed shows no
updates at all, as Obtainium does that.

## Which build is running

Settings shows which build it's in, in two lines under its sections, and
`icebreak --version` prints it, so a report says at once whether it comes from
a stable release, a nightly or a build from source, and whether that has a fix
or a feature. A click on the lines copies them as one line for a bug report:

```
Icebreak v0.4.0-nightly.20261107.12 · Nightly · 59391f96 · 2026-11-07
```

The channel is Stable, Nightly, Pre-release (a release whose version has some
other prerelease part, such as `0.5.0-rc.1`) or Development build, and the
commit and its day, in UTC, follow. A development build's first line names its
commit, not the version of the release it grew from.
`crates/icebreak-releases/src/build_info.rs` makes the text;
`src/build_info.rs` hands it this build's parts, which `build.rs` gives the
commit, and on a phone the build scripts do (`scripts/phone-version`).

A build is a release only when its packaging says so. `Cargo.toml` holds a
stable release's version between releases too, so the version alone would call
every build from source a stable release. `scripts/build-windows`, the
`release` package in the flake (which the AppImage holds), the Arch PKGBUILD,
a release-signed `scripts/build-android` and the Phone builds workflow set
`ICEBREAK_RELEASE`; a plain `cargo run` doesn't, and is a
development build. A nightly says what it is in its version, which only the
Nightly workflow sets.

The commit comes from Git where the build runs in a checkout of this
repository. Nix's sandbox has no Git, so the flake gives it `self.rev` as
`ICEBREAK_COMMIT`, and the commit's time as `ICEBREAK_COMMIT_DATE`; a release
built after `scripts/set-version` has a dirty tree, and the flake's
`dirtyRev` names its commit as well. This makes Nix rebuild the program for a
new commit even when no file it reads changed. A build outside a repository,
such as a source archive, names no commit. A build doesn't look for edits to
files on top of the commit, so a development build can't say it has them.

## Newer releases

Settings' About page shows the build, as the lines under the sections do, and
says whether a newer release is out. A line under the sections tells too:
"Update available" with the release's tag, and a click opens About. About
shows what's new in that release (see below) and offers Update and restart
(when this copy can replace itself), View release, which opens the release's
page in the browser, and Skip this version, which hides that release until a
newer one comes. It also links to the website, the GitHub project and the
Discord server, each button with its mark.

The look is off until a person turns on Check for updates, so a fresh install
makes no request to GitHub. On, Icebreak looks when it starts and every six
hours while it runs, with one request for the list of releases
(`api.github.com/repos/desicebreak/icebreak/releases`) that carries only
`Icebreak/VERSION` as its user agent and no account or identifier. A look nobody
asked for tells of a newer release in a notification, once for each release
(`announced_update` in `layout.toml`), unless notifications are off or the
release was skipped; clicking it opens About. Check now looks once, whatever
the switch says, and doesn't notify. Nightlies count as newer only with
Include nightly builds, so a stable install isn't offered one. A build from
source is never offered an update: its version is that of the release it grew
from, so every later release would look new. A nightly is offered the stable
release that follows it.

`crates/icebreak-releases` reads the list, compares versions with the `semver`
crate and decides what to offer, in functions the tests call without a network.
`src/desktop.rs` keeps the last list for the session (its `Updates`), as
`crates/icebreak-mobile/src/updates.rs` does on a phone, which only ever opens
the release's page; and
`crates/icebreak-rune-settings/src/updates.rs` asks for a look on its timer and shows
what was found, which About draws (`crates/icebreak-rune-settings/src/settings/about.rs`).
The saved choices are `check_for_updates`,
`update_nightlies` and `skipped_update` in `layout.toml`.

It also works out how Icebreak was installed, from the program's path and the
`APPIMAGE` and `FLATPAK_ID` variables: Scoop, Chocolatey, WinGet, the Microsoft
Store, Nix, Snap, Homebrew, Flatpak and a distribution's `/usr` are managed, and
About then says to update through that package manager.

### What's new

The text comes from the release's own description on GitHub, which the release
workflow writes: for a stable release a summary and a "What's new" list, for a
nightly the commits since the previous nightly. `icebreak_releases`' `notes_of`
makes plain lines of it: it leaves out the Install section, the folded "Other changes", the
link to the full comparison and the footer, and it takes the `feat(scope):`
before a commit line and the `by @name in <sha>` after it off. Only the newest
stable release and the newest nightly keep their text in memory. The release's
page has the rest.

### Updating itself

Update and restart is shown only when this copy can replace itself, and
installs only what a person asked for: there is no automatic install, and
About's "Install updates automatically" switch stays greyed out and off.
`src/update/install.rs` does the work, for two installs:

- **A Linux AppImage** that the person can write to. The release's AppImage
  streams to a unique temporary file beside the old one, hashed as it arrives.
  Unless its SHA-256 matches the release's signed `SHA256SUMS.txt` it is
  deleted. It
  then runs once with `--smoke-test` (a minute at most), so a build that
  can't start on this computer never replaces one that can. It is renamed
  over the old file, which is atomic on one filesystem, and Icebreak
  restarts into that path. The running program keeps the old file open
  until then.
- **Windows' installer**, when `unins000.exe` is beside the program (the
  installer wrote it) and the folder can be written to. The release's
  `Icebreak-VERSION-windows-x64-setup.exe` is downloaded to a unique
  temporary file in `%TEMP%\icebreak-update` and checked the same way. Icebreak quits, and a
  hidden `cmd` runs the installer with `/SILENT /SUPPRESSMSGBOXES /NORESTART
  /CLOSEAPPLICATIONS`, waits for it, starts Icebreak again and deletes the
  installer; the installer's log stays beside it. A silent run of the
  installer starts nothing itself, so that `cmd` does. A path that holds a `%`
  or `"` is refused, as `cmd` would read it as more than a name. If `cmd`
  can't start, the old Icebreak starts again.

Everything else is left alone, with the reason on the page: a package manager's
or Flatpak's copy (it updates it), a portable ZIP or a build of one's own
(an ARM64 PC has only the ZIP), a release without the file for this install
(a stable release built without the aarch64 AppImage, say), a release
without `SHA256SUMS.txt` or its signature (every nightly, which is
[unsigned](#nightly-releases)), and a folder that can't be written
to. Any failure (no network, a signature or sum that doesn't match, a failed
start-up check) is shown on the page with the old Icebreak still running and
the downloaded file removed. Cancel stops the current download and cleans up
its temporary file. An immediate retry uses its own file. A file left by an
attempt that died (a crash, a power cut) is removed by a later update once it
is an hour old.
Before anything is downloaded, `src/update/signature.rs` checks the sums'
signature, so a release someone changed on GitHub isn't installed; the sums
then catch a broken or cut-off download.

The window ends with `Exit::Update`, and `main::finish_update`
finishes it once the window, the tray icon and the session are gone. Test it
with `cargo test --profile fast update`: the tests serve files from a
local HTTP server, and on Unix start a script as the AppImage.

### New tags

A setting added by an update shows a NEW tag until the person has been on its
page, and so does its section's entry in the list
(`crates/icebreak-text/src/new_tags.rs`). Each tagged setting is listed there,
in `NEW`, with the release it first shipped in.
A setting is new when that release is newer than the version the person's
`layout.toml` counts as having met (`first_version`) and they haven't left its
section since; leaving the section or closing Settings saves it as seen
(`seen_new`). A fresh install has met every setting that exists, so it sees no
tags until an update brings a setting; a layout from before the tags existed
has met 0.3.0, so everything tagged since shows. Updating over several
releases without opening Settings shows what each one added.

To tag the next new setting, add its key, page and release to the list and
give its setting the key in `Key::tag` (`settings/catalog.rs`), which tags
its row; a test (`every_tagged_setting_has_its_tag`) fails if a listed
setting has no tag. Remove an entry once its release is old.

## Signing releases

Every stable release publishes `SHA256SUMS.txt.minisig`, a
[minisign](https://jedisct1.github.io/minisign/) signature of its sums, and
Update and restart installs nothing without it. Nightlies are unsigned: the
Nightly workflow publishes no signature, so the updater installs no nightly
(see [Nightly releases](#nightly-releases)). The app carries the public
keys, `packaging/keys/*.pub`, and checks with the `minisign-verify` crate. Two
kinds of key sign, and the app takes each only for its own releases:

- **Stable**, `stable.pub`, for every version that isn't a nightly. Its secret
  key is in `~/.minisign/icebreak-stable.key` on the maintainer's machine,
  behind a password, and never on GitHub. `stable-backup.pub` is a second key,
  kept offline apart from the first, for when that one is lost or has to be
  retired: without it, installs would have to be updated by hand.
- **Nightly**, `nightly.pub`, for nightlies only. Nothing signs with it now:
  the workflow has no signing key, and the key stays in the app so that a
  nightly someone signs by hand, the way a stable release is (below), would
  install.

The trusted comment, which the signature covers, is `icebreak TAG
SHA256SUMS.txt`, and the app requires the tag of the release it is
installing, so one release's signed sums can't stand in for another's. Installs
from before the project was renamed ask for the old name's comment instead, and
refuse a release with this one, so releases are still signed with it and the app
takes both ([installs from before the rename](legacy.md)).

The Nightly workflow signs nothing. A stable release is signed on the
maintainer's machine once its sums are final ([Stable
releases](#stable-releases)), with `scripts/sign-release DIR TAG`, which asks
for the key's password and checks the signature against the keys in
`packaging/keys`. Built elsewhere, say by a workflow that leaves a
draft release, the release is signed the same way: download its
`SHA256SUMS.txt`, sign it, upload the signature and publish.

A new key is made with `minisign -G -p packaging/keys/NAME.pub -s
~/.minisign/icebreak-NAME.key`. A build trusts the keys it was built with, so
a key added now signs releases only once the builds that carry it are what
people run; a key retired from the list stops releases it signed from
installing in builds made after.

The tests sign with their own keys in `src/update/testdata`, without a
password; `src/update/testdata/sign` remakes their signatures after a test
changes what it serves.

## The app icon

`assets/icons/app/icon.svg` is Icebreak's icon, Breakaway: a speech
bubble in two pieces on a black tile, the large bright one with the tail pulling
away from the small grey one left behind. The tile keeps it readable on a light
taskbar as well as a dark one. A theme chosen for the icon puts its accent on the
piece ahead and the ink that reads on it behind both (`src/icon.rs`, which finds
the colours by their hex in the file). The UI draws the two pieces in one colour,
`assets/icons/ui/logo.svg`. After changing the icon, run each of
`scripts/make-windows-icon`, `make-macos-icon`, `make-ios-icon` and
`make-android-icon`.

On Linux the window's app ID is `io.github.desicebreak.Icebreak` (`src/icon.rs`).
Wayland desktops show a window's icon only through the desktop entry of that
name, `packaging/linux/io.github.desicebreak.Icebreak.desktop`;
`scripts/install-desktop-entry [EXECUTABLE]` installs it and the icon for
this user, running `target/release/icebreak` unless told otherwise. The
AppImage installs nothing, so Icebreak run from one writes the entry and the
icon to `~/.local/share` itself before it opens its window
(`src/desktop_entry.rs`), with Exec and TryExec naming the AppImage. It
rewrites them when the AppImage has moved, and leaves them alone when a package
has its own entry in `XDG_DATA_DIRS`, or an AppImage manager such as Gear Lever
made one that runs the same file. On X11 the window also carries the icon
itself. Notifications name the entry, so the notification server shows the
same name and icon.

On Windows, `build.rs` compiles `packaging/windows/icebreak.rc` with `llvm-rc`,
or the Windows SDK's `rc.exe` where there is none,
and links the icon into `icebreak.exe`, for Explorer and shortcuts; the window
loads it from there for its title bar and the taskbar, each at the size
Windows draws it. After changing `assets/icons/app/icon.svg`, run
`scripts/make-windows-icon` to regenerate `assets/icons/app/icebreak.ico`.
