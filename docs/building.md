# Native builds

## Shells

On Windows, build, run and test directly with Cargo in PowerShell; see
[Windows](#windows) for prerequisites. On Linux, Nix brings the pinned
toolchain and libraries for development, building and testing
([without Nix](#without-nix) works too). The Nix shells cover
development and cross-builds:

- `nix develop path:./nix` is the x86_64 and aarch64 Linux development shell.
  Run every `cargo` command
  in it, as `nix develop path:./nix --command cargo ...`. It also provides
  `bun` for the fake Discord.
- `nix-shell --impure testing/display/shell.nix` adds Weston,
  PulseAudio, the ALSA plugins and FFmpeg to it, for the private display that
  `scripts/ui-session` starts.
- On x86_64 Linux, `nix develop path:./nix#windows` and
  `nix develop path:./nix#windows-arm64` cross-build for Windows x64 and ARM64
  with MSVC. See the [Windows beta guide](windows-beta.md).
- On x86_64 Linux, `nix develop path:./nix#android` has the Android NDK, SDK
  build tools, a JDK and Kotlin; see [Android](#android).

The repository's own `flake.nix` builds no shell, only the package that
`nix profile add github:desicebreak/icebreak#icebreak` installs, from
`nix/package.nix`. It shares the codec and
system libraries with the development shell through `nix/native.nix`. Both
flakes pin the same revision of `nixos-unstable`. The nightly's Linux and
Windows builds run on self-hosted NixOS runners with their own Nix. `nix build`
puts the package in `result`. The root flake also builds the AppDir used to
package the [AppImage](packaging.md#linux-appimage).

`nix/package.nix` holds one hash per Git dependency's repository and commit,
in `outputHashes`. Moving a Git dependency to another commit needs a new
hash there; a `nix build` with the old one prints it.

### Without Nix

On Linux, `cargo run --locked` works without Nix too, with rustup, which installs
the Rust version in `rust-toolchain.toml`, and the tools and libraries the Arch
package builds with, in `packaging/arch/PKGBUILD`. Cargo downloads the same
libwebrtc archive the Nix shell pins.

## Nix binary cache

The public cache at [nix.desu.re](https://nix.desu.re/) provides the package
and development shells built for `main`. The maintainer's daily
[package flake](https://github.com/blockgameentity/pkgs) uses its own nixpkgs
revision, so its Icebreak build can have a different store path. Nix builds
locally when a matching path is missing.

Both Icebreak flakes use your existing Nix settings. If you already use this
cache, skip setup. Otherwise, enable it only if you trust the maintainer to
sign packages for your system.

**NixOS** — Add these settings to your system configuration and rebuild.

```nix
nix.settings = {
  extra-substituters = [ "https://nix.desu.re/desu" ];
  extra-trusted-public-keys = [ "desu:hGuTEgUS2RSA7zMvzOjAqHYNV3LUs6gZGym8Lkdkcck=" ];
};
```

**Other Nix installations** — For a multi-user installation, have the
administrator add these lines to `/etc/nix/nix.conf` and restart the Nix
daemon. For a single-user installation, use `~/.config/nix/nix.conf`.

```ini
extra-substituters = https://nix.desu.re/desu
extra-trusted-public-keys = desu:hGuTEgUS2RSA7zMvzOjAqHYNV3LUs6gZGym8Lkdkcck=
```

Check that `nix config show substituters` lists the URL and
`nix config show trusted-public-keys` lists the `desu:` key. On a multi-user
installation, accepting a flake prompt alone can't authorize a new signing
key for the daemon.

## App assets

The repository's `assets/` directory holds the app icons in `icons/app/`
and the interface icons in `icons/ui/`. The `fonts/` directory is split into
`dm-sans/`, `atkinson-hyperlegible-next/` and `display-names/`.
Screenshots for the README and AppStream are in `images/`, recorded
instruments in `sounds/instruments/`, Twemoji artwork in `twemoji/`,
and the built-in template for `icebreak theme new` in `themes/template/`.
Third-party licences are in `licenses/`. The window embeds
`keybinds/default.toml` for its [built-in shortcuts](keybinds.md).
See the attribution
for [fonts](third-party/fonts.md), [icons](third-party/icons.md) and
[Twemoji](third-party/twemoji.md).

`docs/images/icebreak.png` is a copy of `assets/images/icebreak.png` kept for
older releases: their AppStream metadata (v0.2.0 to v0.4.1 and the 0.5.0
nightlies before the move) links to it on `main`, and software centres show
it as the screenshot. It can go once those releases are out of use.
Both are `#general` of `testing/envs/example.json` at 1920x1080:
`scripts/ui-session start --discord --fake-args '--env testing/envs/example.json' --size 1920x1080`.

## Dependencies

Icebreak pins Rust 1.100.1 and builds its window on Rune, a git dependency at
the revision `crates/icebreak-rune/Cargo.toml` names. Cargo.lock pins the
complete Rust graph. See [dependency sources](#dependency-sources) and
[how the window is built](client/rune.md#how-its-built).

The Matrix SDK revision follows the pinned MatrixRTC revision. Keep those two
sources together when upgrading.

Emoji are drawn in Mozilla's Twemoji font (`assets/fonts/twemoji-mozilla`, CC-BY 4.0
artwork under Apache-2.0 code), which the window carries; the [Twemoji
attribution](third-party/twemoji.md) lists the source and credits.
`scripts/release_package.py` copies the licences and attribution into each
package and lists Twemoji in `THIRD-PARTY.json`. See [how to update the
font](third-party/twemoji.md#updating).

LiveKit's Rust crates must stay on the mutually compatible versions in
Cargo.lock. The manifests pin the LiveKit API, protocol and WebRTC build
helper versions. Use targeted Cargo updates and upgrade LiveKit against the
MatrixRTC lockfile, then rebuild the native media stack. On Linux, the Nix shell
supplies libwebrtc `webrtc-51ef663`, matching webrtc-sys-build 0.3.18.
The [vendored build helper](../vendor/webrtc-sys-build/README.icebreak.md)
uses zip 9 for extraction and keeps the same native library on all platforms.
Updating the upstream helper requires updating the archive URL and checksum in `nix/native.nix`
(Linux) and `nix/flake.nix` (Windows) too.

The Linux environment includes ALSA, PulseAudio, fontconfig, FreeType, GLib,
Wayland, X11, Vulkan, OpenGL, OpenSSL, Clang 23, CMake, pkg-config and
Protobuf. It uses the host's graphics driver under `/run/opengl-driver/lib`. A
real display session is required to open the window. It draws on the GPU by
default; `--renderer software` or turning off Settings' Render with the GPU
draws on the CPU, and a GPU that can't start falls back to the CPU by itself.
See [the window](client/window.md#building-and-running).

The first build downloads dependencies and compiles native C++. Cargo uses every
core. On a machine with 8 GB of memory, set `CARGO_BUILD_JOBS=2` so the Matrix
SDK and the C++ media bindings do not exhaust it.

Development builds omit debug symbols for dependencies; the app keeps line
tables. They optimize DeepFilterNet's crates and turn off tract-core's debug
assertions, which reject its model; see Cargo.toml. Release builds strip
symbols and use thin LTO with one codegen unit per crate, for a smaller
binary at about twice the cold build time. Use them for builds people run.
The `measure` profile optimizes like release, without LTO and with many
codegen units so it builds quickly, keeps symbols and builds incrementally. Use it for
[measurements](measurements/README.md) and profiling: `cargo build --profile
measure`. The `fast` profile builds in a target folder of its own,
`target/fast/`, with the same settings except that the workspace's own crates
build at opt-level 1; dependencies stay at 3. Use it for tests, local runs and
checks: `cargo build --profile fast` or `cargo test --profile fast`. Builds to
measure then stay apart from the ones everyday work replaces, and don't run
the app's own code at opt-level 1.

The Linux x86-64 Nix dev shell links Rust binaries with mold through Clang
(`CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER`, set in `nix/flake.nix`), which
links the binary and every test binary faster than the system linker does;
outside that shell the system linker is used. Linux aarch64 links
with lld, and Windows with `lld-link` (`.cargo/config.toml`).

### Building and testing one crate

The workspace is 38 crates under `crates/` ([architecture](architecture.md#the-crates)
lists them by layer), so an edit rarely needs more than the crate it is in:

```sh
cargo check --locked --profile fast -p icebreak-app-admin
cargo test --locked --profile fast -p icebreak-app-admin
cargo test --locked --profile fast -p icebreak-core history   # a name filter
cargo clippy --locked --profile fast -p icebreak-rune-kit --all-targets -- -D warnings
```

Cargo builds the crate and what it depends on, once for each set of features.
A run of one crate with `-p` turns on only that crate's own default features,
not the ones `--workspace` unifies from the others. So a crate whose code is
behind `discord` or `plugins` and doesn't default to them (`icebreak-audio`
behind both, `icebreak-media` behind `discord`; the `icebreak-app-*` crates
other than `app-plugins`, `icebreak-core` and `icebreak-protocol` behind
`plugins`) is checked with the feature named, as
`-p icebreak-app-admin --features plugins`, or through a crate that turns it
on. Core and the area crates have no network feature: they build the same for
every network. The window crates default to `plugins` and always have
Discord. `scripts/check` builds the workspace, which has the features the
release has, so run it once before the last commit; a single-crate run is for
while you work.

The features:

| Feature | Where | What it turns on |
|---|---|---|
| `desktop` | root | the window, the desktop around it and `discord` |
| `discord` | root, audio, media, themes | Discord's code; the window shows it in every build |
| `matrix` | root, media | Matrix beside Discord (`icebreak-matrix`); the window and core ask the networks registered, and take no feature for it |
| `plugins` | root, core, `icebreak-app-*`, audio, discord-text, plugin-types, protocol, themes, window crates | the plugin system |
| `test-fixtures` | core, `icebreak-app-*`, audio, discord-text, discord-voice | sample states, and audio that opens no device; turn it on in `[dev-dependencies]` |
| `testing` | window crates | the hooks and items the headless tests read; `icebreak-rune`'s dev-dependencies turn it on |
| `tooling` | `icebreak-rune` | Rune's headless flags in a release build |

LiveKit is a dependency of the audio, media, Matrix and Discord voice crates,
not a feature. [Networks](#networks) has the builds' combinations.

A plain `cargo build`, `cargo build --workspace` (`scripts/check`'s) and
`scripts/ui-session`'s build give `icebreak-core`, the window and the binary
the same features, so after an edit only the first of them compiles: Cargo
compiles a crate once per set of features, and these three are the slowest.
What keeps them alike is that the programs ui-session runs beside Icebreak,
`testing/tray_host.rs` and `testing/record_host.rs`, are the package
`testing/hosts`, not examples of the root: an example builds with the root's
dev-dependencies, which turn on `icebreak-core/test-fixtures`. Tests do build
with that feature, so `cargo test` compiles those crates once more, apart from
these.

### Dependency sources

Icebreak patches these crates in `vendor/`, through `[patch.crates-io]` or a path
dependency in Cargo.toml:

- `matrix-rtc-livekit`: Element's matrix-rust-rtc at `5831af8`, with native
  audio tracks and cancellable joins.
- `webrtc-sys`: webrtc-sys 0.3.35 with a Windows link fix, capture leveling,
  remote track volume and camera capture from pooled buffers.
- `davey`: davey 0.2.1, keeping its key packages when a Go Live stream's group
  id changes while the join is pending.
- `tungstenite`: tungstenite 0.30.0, giving back the read buffer a large frame
  such as Discord's READY grew.
- `deep_filter`: libDF, DeepFilterNet's Rust implementation, from its
  repository at `7b14b89` (crates.io has only its 0.2.5), with the model it
  builds in, ported from tract 0.21 to tract 0.23.
- `cros-libva`: cros-libva 0.0.13, the libva bindings used for surface sharing,
  building against libva 2.24, whose VP9 encoding parameters gained fields,
  with handles on surfaces it doesn't own, exports one layer per plane, and
  video processing, which converts a screen capture for the encoder.
- `rune`: Rune's main crate at the window's rev, whose Android host has a
  Return that adds a line, commits a composed word before a press and
  keeps the cursor when the keyboard marks a word (its
  [README](../vendor/rune/README.icebreak.md)). `scripts/build-android` takes
  the Kotlin host from it too.
- `rune-gpu`: Rune's GPU backends at the window's rev, whose Vulkan backend
  copies one plane of NV12 or P010, for the DMA-BUFs video decodes into, and
  reuses its command pools, and whose DirectX 12
  backend offers the 16-bit formats, for the textures it decodes into on Windows.
- `rune-staging`: what Rune copies a frame's changes to the GPU through, at the
  window's rev, keeping enough memory for a picker full of playing pictures.
- `rune-media-surface`: Rune's video surfaces at the window's rev, importing
  NVIDIA's NV12 and P010 DMA-BUFs one plane per image, whose chroma Rune read
  as zeros, each plane at its own modifier, and tone mapping HDR to SDR as
  Icebreak's screen share does.
- `ssip-client`: ssip-client 0.10.2, Speech Dispatcher's protocol for Speak
  Message, without the `log` release limit that clashed with cros-libva's,
  and not logging the text it sends.

`vendor/x264-src` isn't a patched crate but x264's own C source, unchanged and
trimmed to what an 8-bit encoder library uses, with a build script in place of
its configure and Makefile. Go Live off Linux's GPU paths and the camera off
Linux encode H264 with it; Linux builds don't build it, and encode H264 on a
GPU only. NASM assembles its x86-64 code, so every shell, package and native
build off Linux needs `nasm`.

`vendor/ffmpeg-src` is FFmpeg's source trimmed to libx264 on Windows x64, its hardware encoders
(NVENC, AMF on Windows, VA-API on Linux), its HEVC decoder and, on Windows,
its H.264, HEVC and AV1 decoders through D3D11VA, with
nv-codec-headers', AMF's and libva's headers and configure's output for
Linux and Windows, all made by its `update.sh`, which configures Windows
with clang-cl against the MSVC runtime and SDK cargo-xwin downloads; three
patches let NVENC, AMF and VA-API change their bitrate without a keyframe,
and a fourth keeps the H.264 decoder's assembly under the prefix.
Only builds off Linux use it: its Linux configuration (`gen/linux-*`,
`src/va.c` and libva's headers) goes unused until `update.sh` drops it.
Its build script compiles it, and NASM assembles its x86-64 assembly, with
every symbol prefixed, apart from the FFmpeg in libwebrtc, and it loads
libva, NVIDIA's driver and AMD's AMF runtime only when an encoder opens.
Its `README.icebreak.md` explains the rest. Targets without a `gen/` folder build without hardware
encoding or H265 decoding.

Each has a `README.icebreak.md` with its changes.

Crates that aren't vendored are in
`~/.cargo/registry/src/index.crates.io-*/NAME-VERSION/`. The Matrix SDK is a git
dependency; its checkout is `~/.cargo/git/checkouts/matrix-rust-sdk-*/c6ad52e/`,
the short form of the revision pinned in Cargo.toml. libwebrtc's headers are in
`$LK_CUSTOM_WEBRTC/include` inside the development shell.

### Media libraries

Three libraries decode and encode media, each for its own formats. The C
files named here are in `crates/icebreak-media/native/`.

- Linux uses standalone libyuv, libvpx, dav1d and FFmpeg through pkg-config.
  The Nix build in `nix/media-ffmpeg.nix` builds FFmpeg 9.1 with the file
  demuxers, the software H264 and audio decoders, the VA-API H264 encoder
  and H264, H265, AV1 and VP9 decoding, and the resampler needed by Opus.
  Its patch, `nix/vaapi-bitrate-without-idr.patch`, lets the VA-API encoder
  follow a new bitrate. Networking is off.
  The development shell also provides full FFmpeg command-line tools for
  fixtures. Other platforms get the codec headers from the LiveKit archive.
  `decode.c` handles VP8 and H264. `av1.c` uses dav1d for AV1.
  `video.c` plays video files: libavformat demuxes, libavcodec decodes
  H264 and the sound, libvpx VP8 and VP9, dav1d AV1, and libyuv converts to
  RGBA. It also decodes the soundboard's MP3
  and Ogg sounds, which have no pictures. `vp8.c` and `clip.c` encode VP8 and VP9
  with libvpx, `picture.c` scales with libyuv, and on Windows `camera.cc`
  captures through libwebrtc's capture module. On Linux, cameras film
  through PipeWire in Rust, and libyuv converts their pictures to I420 for
  LiveKit.
- `vendor/ffmpeg-src`, off Linux, holds the GPU encoders, which
  `hwenc.c` drives, and the HEVC decoder for watched H265 streams, in
  `hevc.c`, and video attachments, in `video_hevc.c`. HEVC file playback is
  enabled on targets where this library is built (currently Windows).
- `vendor/x264-src` encodes H264 on the CPU for Go Live and the camera.
  On Windows x64, FFmpeg links it privately and `h264_ffmpeg.c` uses the
  libavcodec API. Other non-Linux targets use `h264.c` directly.
- FFmpeg uses VA-API to encode H264 and decode AV1, H265, H264, VP9 and VP8 on
  the GPU into DMA-BUFs, in `crates/icebreak-media-hw` with its `vaapi`
  feature ([video on the GPU](client/video.md)). It links `libva` and
  `libva-drm`, which the development shell names with
  `CROS_LIBVA_H_PATH` and `CROS_LIBVA_LIB_PATH`; libva isn't on
  `PKG_CONFIG_PATH`, where webrtc-sys's build would find it too.
- The `pipewire` crate takes screen captures from PipeWire, the OS's API
  for them, in `crates/icebreak-media-hw` with its `screencast` feature,
  and `ashpd` asks the screen cast portal over D-Bus. It links
  `libpipewire-0.3`, found by `pkg-config`; the development shell has it.
- vulkanalia, Vulkan's API generated from its registry, encodes on the GPU
  through Vulkan Video in `crates/icebreak-media-hw` with its `vulkan`
  feature. It loads `libvulkan` when an encoder opens; nothing links it.
  The feature's build script compiles the encoder's WGSL compute pass to
  SPIR-V with `rune-wgsl`, at the window's Rune rev.

For the standard Linux executable, the following lists no libwebrtc
bindings. Workspace tests and the optional legacy Matrix engine still use them.
The Linux Nix shell prefixes the SDK archive’s FFmpeg and PipeWire symbols
so a test peer cannot override Icebreak’s hardware decoders or camera discovery.

```sh
cargo tree --locked -p icebreak --edges normal,build | grep -E 'libwebrtc|webrtc-sys'
```

On NixOS, a binary run outside `nix develop` opens NVENC only with
`LD_LIBRARY_PATH=/run/opengl-driver/lib`, which the dev shell and the Nix
package's wrapper add. Icebreak names the libva driver for each render node
itself, but `vainfo` or FFmpeg's command line on a host that sets
`LIBVA_DRIVER_NAME=nvidia` needs `env -u LIBVA_DRIVER_NAME` to reach AMD's
or Intel's driver.

## Checks

`scripts/check` enters the development shell itself when Nix is installed, and
uses the tools already installed otherwise. `scripts/check --fast`
builds with the `fast` profile, as local work does. It checks formatting,
documentation links, the crate graph and plugin fixtures, runs Clippy with warnings denied,
and tests the workspace. It then builds the default workspace binaries and
runs `target/fast/icebreak --smoke-test`. The default desktop build includes
Discord and plugins (see [Networks](#networks)).

Clippy checks more than its defaults: the root `Cargo.toml`'s
`[workspace.lints]` adds lints against clones, copies and collections the
code doesn't need, against leftovers such as `dbg!` and `todo!`, and asks a
reason on every `#[allow]` and a `// SAFETY:` comment on every `unsafe`
block. Each crate takes them with `[lints] workspace = true`. An allow that
only one build needs, such as dead code outside Windows or a `&mut` only
Discord uses, goes in `#[cfg_attr(<that build>, allow(...))]`.

The workspace tests exercise the plugin API, bridge and helper. The final
plugin checks run Clippy and compile the tests for `icebreak-core` with
`--no-default-features --features plugins`. This catches dependencies on
features enabled by other workspace members. The [CI jobs](../CONTRIBUTING.md#pull-requests)
split those checks across two runners. See [the measurement method](measurements/README.md#the-plugin-helper)
for the separate plugin benchmarks.

`scripts/check --matrix` adds more after those, one at a time, as two compiles
at once can run a machine out of memory: the tests with Matrix listed, and
Clippy for Matrix's libwebrtc engine; then, in `target/check-combinations/`
so their binary doesn't replace the desktop one, Clippy for the window with
Discord alone, which the Windows release ships, and the builds without the
window: Clippy with Matrix alone, in the program and the core, and the
headless build's Clippy and smoke test with Matrix and Discord. Run it before
a release and after a change to code that Matrix shares. Its tests run with
`ICEBREAK_TEST_NETWORKS=discord,matrix`: where no program registers its
networks, as in core's and the window's tests, the tests list the networks
it names by id, and Discord alone without it. Each
step prints `=== step` and `rc=N` when it ends, with Rust's errors when it
fails, and keeps its full log under `target/check/`. The script runs every
step and exits non-zero if any failed.

A new worktree starts with an empty `target/`, and its first check compiles
every dependency. `scripts/warm-worktree`, run inside it
before the first build, copies the main checkout's `target/fast/` and
`target/check-combinations/` as reflinks, which share disk space with the
originals, and cleans the crates whose sources are in the repository, so those
build from the worktree's own files. The first check then takes about 3.5
minutes. Reflinks need a filesystem such as btrfs.

`vendor/ffmpeg-src` and `vendor/x264-src` build only off Linux, so
`scripts/check` doesn't compile them; a change to them is checked with the
Windows build (`scripts/build-windows`) or on a Mac. After a change to a
crate, run Clippy on it first, `cargo clippy --profile fast -p <crate>
--all-targets -- -D warnings`, to catch lints in seconds before
`scripts/check`.

The GPU decoding tests in `icebreak-media-hw` decode the recordings in
`testing/fixtures/` on each render node whose libva driver is the one
`LIBVA_DRIVER_NAME` names, and pass without testing on a machine with none.
On an Intel GPU, the development shell has Intel's driver:

```sh
LIBVA_DRIVERS_PATH=$ICEBREAK_IHD_DRIVERS LIBVA_DRIVER_NAME=iHD \
  cargo test --profile fast -p icebreak-media-hw --features vaapi -- --nocapture
```

The Vulkan Video tests (`--features vaapi,vulkan`) encode on each GPU whose
Vulkan driver encodes; on Intel, ANV offers its encoder with
`ANV_DEBUG=video-encode`.

`icebreak-rune-calls`' colour tests (`colour`) decode the same recordings
there, draw them as the window does on a Vulkan device of the same GPU, and
check the colour bars, so a GPU whose pictures Rune imports wrongly fails.
Its HDR tests (`hdr_tests`) do the same with the 10-bit recordings and check
each column's tone mapped value.

`git config core.hooksPath .githooks` turns on the pre-commit hook, which
checks formatting only, so commits stay quick.

`scripts/crate-graph --check` reads `cargo metadata --no-deps --offline`,
compiles nothing and fails on a dependency edge the layers
([architecture](architecture.md#the-crates)) don't allow, in a second; run
`scripts/crate-graph` to see the graph by depth, and `--edges` to list each
crate's dependencies.

Tests open no sound device. A crate's tests, with `icebreak-audio`'s
`test-fixtures` feature on (the crates whose tests play or record turn it on
in `[dev-dependencies]`), play to and record from silent stand-ins that
take and give samples at a device's pace (`audio_io::silence_audio`), so a
test is never heard and never hears the room. The ignored device tests use
the system's devices when `ICEBREAK_TEST_AUDIO` is set; set it only with
`PULSE_SERVER` naming a private PulseAudio of null sinks, as
`scripts/run-framework-isolated --audio` makes, never the desktop's own.

## Seeing the app

`scripts/ui-session` runs Icebreak on a private Weston display, for screenshots and
checks by hand, without touching the desktop or a real account:

```sh
scripts/ui-session start      # the preview; --discord for the fake Discord
scripts/ui-session do 'click 40 100' 'type hello' 'key enter' 'shot sent'
scripts/ui-session relaunch   # rebuild and restart Icebreak on the same display
scripts/ui-session stop
```

`start` builds the default build into `target/fast/icebreak`
and runs a copy of it: on the preview, or with `--discord` against the fake
Discord. Screenshots go to `.local/ui-session/shots/`, and `scripts/ui-session
--help` lists every option and command. `start --tray` adds a stand-in tray on
the session's bus; see [the tray](tray.md#testing). `start --plugins` also
builds the plugins' helper, without which none runs.

`start --matrix` signs in to the local Matrix stack
(`scripts/test-stack up`) as a disposable account, Alice, which Icebreak's
`--voice-demo` makes with Bob, a Space ("Icebreak voice test") and its voice
room Lounge; its calls run on the pure-Rust engine
([its doc](matrix/rust-webrtc.md)), or with `--matrix libwebrtc` on
libwebrtc. The accounts are made with no session
bus, so their credentials go to a private file in the session's data folder,
never to the desktop's keyring. A call on the engine, for example:

```sh
scripts/ui-session start --matrix
scripts/ui-session do 'click 36 101' 'click 141 99' 'sleep 3' 'click 141 99' 'shot call'
```

Run it outside `nix develop`, whose temporary folder makes Weston's socket
path too long.

For demo footage, the session records its display at 60 frames a second:

```sh
scripts/ui-session start --discord --size 1920x1080 --cursor 32
scripts/ui-session do 'record start tour' 'glide 400 600' 'click 170 264 glide' \
  'glide 1000 500' 'scroll -1200 1.5' 'sleep 1' 'record stop'
```

`testing/record_host.rs` takes the frames through Weston's capture protocol
and ffmpeg encodes them to `.local/ui-session/videos/tour.mp4`, which later
starts keep. `--zoom` opens Icebreak at that zoom level, `--cursor` shows the
pointer, `glide` and `click … glide` move it as a hand would, `scroll
PIXELS SECONDS` scrolls smoothly as a touchpad whose fingers stay down,
`fling PIXELS SECONDS` as one at a steady speed whose fingers then lift,
and `wheel NOTCHES SECONDS` turns a mouse wheel notch by notch. Weston's headless display repaints about
58.5 times a second at most, so about one frame in 40 repeats the one
before.

To see how smoothly a list moves, `start --refresh HZ` gives the display
another refresh rate, and `steps` records every repaint's row sums instead
of a video:

```sh
scripts/ui-session start --discord --size 1920x1080 --refresh 180 --bin target/fast/icebreak
scripts/ui-session do 'move 900 500' 'steps start notch 400 1300' 'wheel -1' 'sleep 1' 'steps stop'
testing/frame_steps.py .local/ui-session/videos/notch.rows --from 60 --to 1000
```

`testing/frame_steps.py` matches each repaint's rows against the one
before and prints how far the list moved on each repaint, the time between
repaints and between moves, the repaints that showed no move while it
moved, and how even the steps were. Weston's headless output times its
repaints in whole milliseconds and waits at least one more, so a busy
display repaints every `floor(1000 / HZ) + 1` ms or a little over: 180
gives about 164 repaints a second, 250 about 196. The window's own
timings come from its frame trace (`ICEBREAK_LOG=debug`, target
`icebreak::frames`; see [the window](client/window.md#building-and-running)).

## Networks

The default desktop and phone builds register Discord, Fluxer and Matrix.
The Windows release is the exception, with Discord alone
([packaging](packaging.md#windows-zips-and-installer)). The desktop window
needs Discord. Matrix uses its Rust call engine. The
`matrix-libwebrtc` feature selects its legacy call engine for comparison.
The Linux package includes the MatrixRTC source in its source archive.
An explicit Discord-only desktop build remains available.

```sh
cargo build --release
cargo build --release --no-default-features --features desktop,plugins
```

A Discord-only build signs in by linking Discord by QR code, and connects with
the account linked on the device from then on. Its voice needs no
libwebrtc: Opus is ropus, echo cancellation and gain control are sonora, and
devices are listed and opened by `audio_io` (cpal, libpulse, WASAPI). Matrix's calls run on a pure-Rust stack and open devices as
Discord's do. Only `--features matrix-libwebrtc`, which puts them back on
libwebrtc, builds the LiveKit SDK into `icebreak-matrix`, the vendored
`matrix-rtc-livekit` and `icebreak-audio`, and lists devices through LiveKit,
as those calls choose them. A build without `desktop`, such as
`--no-default-features --features matrix,discord`, has no window: it runs only
the commands that need none.

`ICEBREAK_DISCORD_TEST_SERVER=http://127.0.0.1:18400` points Discord at
`testing/fake_discord.ts` (`bun testing/fake_discord.ts --port 18400`). It uses
a test token instead of the linked account, so the real token never reaches it.
`scripts/test-fake-discord [FILTER]` runs the ignored tests in
`crates/icebreak-discord/tests/fake_server/` with the `fast` profile, or those
a filter names, such as `forum` or `calls_in_dms`, a second or so apiece. Each starts a
fake of its own, so none depends on another and a filter runs any alone. `cargo
nextest`, in the development shell, runs them side by side, eight at a time
(`.config/nextest.toml`), and the whole file takes about 15 seconds; without
it, `cargo test` runs them one after another in about a minute. The script uses
the same runner for the ignored Discord tests of `icebreak-discord-text`,
`icebreak-discord-voice` and `icebreak-core`, which take turns on one fake,
and for `crates/icebreak-discord/tests/fake_env.rs`, which loads the example
environment on a separate fake.

`--env PATH` replaces the fake's built-in content with an environment, for
demos, promo recordings and screenshots. An environment is a JSON file, or a
TypeScript module whose default export is the environment. It sets up the
account, people with avatar pictures, statuses and friendships, DMs and
group DMs, and servers. A server has roles, members, categories, text
channels with history and unread counts, and voice channels with people in
them. One of those people can stream a video file with Go Live.
`testing/fake_discord_env.ts` defines the format as TypeScript types, and
`testing/envs/example.json` uses every part of it:

```sh
scripts/ui-session start --discord --fake-args '--env testing/envs/example.json'
```

Media paths are relative to the environment file. Videos need `ffprobe` and
`ffmpeg`. A streamed video is converted once to the fake's stream formats,
and the result is cached in the system's temporary directory. Without
`--env`, the fake serves its built-in content unchanged, and the tests rely
on it.
`ICEBREAK_DISCORD_TEST_UNLINKED=1` starts Icebreak unlinked, to link against the fake.
[Network memory](measurements/README.md) compares the three builds.

With [direnv](https://direnv.net/), the repository's `.envrc` loads the Nix
development shell when you enter the folder, so commands need no
`nix develop` prefix. On NixOS, `programs.direnv.enable = true;` installs direnv
with nix-direnv, which caches the shell.

## Windows

The Linux cross-build supplies the matching x64 or ARM64 Windows WebRTC
archive through the Windows Nix shell. The executable uses static CRT linkage
to match LiveKit. See [Windows ZIPs and installer](packaging.md#windows-zips-and-installer)
for the steps to package both architectures.
`scripts/build-windows [discord|full] [options]` builds the full preview, the
default build with every network, or with `discord` the Discord-only release,
and passes the options to `scripts/package-windows.py`, such as
`--no-installer`.
`scripts/package-windows.py`, which `scripts/build-windows` runs, makes the
flavour's portable ZIP. On x64 it also compiles the Inno Setup installer,
`packaging/windows/icebreak.iss`, with Wine. The first run downloads Inno Setup's installer,
pinned by SHA-256, and installs it into its own Wine prefix in
`.local/windows/inno-setup`. Wine makes the prefix first, with no display, and
then runs the installer under `xvfb-run`, since it opens windows even when
silent; a prefix made inside `xvfb-run` can stall and be left without its
32-bit half. `--no-installer` makes only the ZIP, and
`--installer-from-zip ZIP` makes the installer from an x64 ZIP.

Binaries people download name no folder of the machine that built them.
Rust embeds source paths for panic messages, and C's `__FILE__` reaches
AWS-LC's errors and asserts, so a plain build names its builder's home folder
thousands of times, through `~/.cargo`. `scripts/release-env TARGET`, sourced
before `cargo build --target TARGET`, maps the home folder, Cargo's folder and
the repository to `/home`, `/cargo` and `/icebreak` with `--remap-path-prefix`
and Clang's `-ffile-prefix-map`. On Windows it takes `cargo xwin env`'s
environment and adds the C flags to it, since `cargo xwin build` sets the
`CFLAGS_<target>` the `cc` crate reads first; `scripts/build-windows` uses it.
For Windows ARM64, `ring` calls `clang` directly. The script sets
`--driver-mode=cl` so it accepts clang-cl's SDK include and path mapping flags.
The script also gives bindgen the real target. The thorvg-sys build script passes
`--target=x86_64-none-elf` on every cross build, which can't read the MSVC
headers.
`scripts/package-windows.py` refuses an executable holding the home folder's
path in UTF-8 or UTF-16. A Linux build from the dev shell needs the same, and
its linker also writes a RUNPATH of `$PWD/outputs/out/lib` and Nix store
folders into the binary; the [AppImage](packaging.md#linux-appimage) avoids both by
building in the Nix sandbox.

On Windows, use native Cargo for development, builds and tests; Nix is not
required. Published packages are still made by the Linux MSVC cross-build.
A native development build names this machine's folders and must not be
shipped. Install these prerequisites before running Cargo:

- Rust through rustup; `rust-toolchain.toml` pins Rust 1.100.1. Use the host's
  MSVC toolchain, `x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc`.
- Visual Studio Build Tools with the **Desktop development with C++**
  workload, including the MSVC build tools for the target and a Windows 10 or 11 SDK.
  These supply the MSVC linker, headers and libraries; Cargo alone does not.
- LLVM/Clang for Windows, including `clang-cl`, `libclang.dll`, the Rust
  linker `lld-link.exe`, and preferably `llvm-rc`. Standalone LLVM or
  Visual Studio's **C++ Clang tools for Windows** can supply these tools.
  Ensure `libclang.dll` is installed and `lld-link.exe` is on `PATH`. The SDK's
  `rc.exe` can replace `llvm-rc`.
- NASM, available on `PATH`, for FFmpeg's x86-64 assembly.

Use **Developer PowerShell for VS** so the MSVC tools and SDK are available,
and add LLVM's `bin` directory to `PATH`. bindgen, which `thorvg-sys` runs,
finds `libclang` only through `LIBCLANG_PATH`, `llvm-config --prefix` or
`LIBRARY_PATH`, never `PATH`. For a default standalone LLVM installation,
set it in the same PowerShell session:

```powershell
$env:Path = "C:\Program Files\LLVM\bin;$env:Path"
$env:LIBCLANG_PATH = 'C:\Program Files\LLVM\bin'
```

Adjust both paths if LLVM is installed elsewhere. A network connection is
needed once for the libwebrtc archive.
`vendor/ffmpeg-src/build.rs` and `crates/icebreak-media/build.rs` select
`clang-cl` for MSVC targets only when `CC`/`CXX` are unset, because FFmpeg's x86
assembly and the camera shim's Clang warning flags need it; an explicitly
selected compiler wins.

```powershell
cargo build --locked --profile fast
cargo run --locked --profile fast -- --preview
cargo test --locked --profile fast -p icebreak-core history
```

The downloadable package needs none of these tools to run.

Before accepting the Windows build, check text entry, selection, copy/paste,
keyboard focus, navigation, both renderers, resizing, normal close, and reopen
on the tester's actual GPU.

## Android

Android is an x86_64 Linux cross-build. `nix develop path:./nix#android` brings
everything from Nix: the NDK r27c, platform 35 and build tools 35.0.0 (`aapt2`,
`d8`, `zipalign`, `apksigner`, for [Rune's packager](https://github.com/anomalyco/rune)),
JDK 17, Kotlin, `nasm`, `rustup` and LiveKit's Android libwebrtc for each ABI.
The first entry downloads the SDK, a few GB; the Nix store keeps it. The SDK
licence is accepted in `nix/flake.nix`, for this shell only.

The shell sets, for `aarch64-linux-android` and `x86_64-linux-android`, the
NDK's API 26 clang as `CC_<target>`, `CXX_<target>` and the Cargo linker,
`AR_<target>`, and `BINDGEN_EXTRA_CLANG_ARGS_<target>` with the NDK sysroot.
`CLANG_PATH` is the NDK's clang, since bindgen asks it for include folders and
the shell's own clang would answer with the host glibc's. It also sets
`ANDROID_HOME`, `ANDROID_NDK_HOME` and `ANDROID_NDK_LATEST_HOME`, `JAVA_HOME` and
`KOTLIN_HOME`, which `rune android build` reads. Its hook runs
`rustup target add` for both targets, which takes a moment the first time.

The shell leaves `LK_CUSTOM_WEBRTC` unset: webrtc-sys takes one archive in it,
so a command names the target's. `ICEBREAK_ANDROID_WEBRTC_AARCH64` and
`ICEBREAK_ANDROID_WEBRTC_X86_64` hold the two folders, and the Linux archive the
default shell sets would fail the link.

`scripts/check-android [aarch64|x86_64]...` enters the shell and runs
`cargo check --locked --profile fast` for `icebreak-core`, `icebreak-discord`, `icebreak-rune` and
`icebreak-mobile` on each target, or on both without arguments, into `target/android-<triple>`.
To run another command, set the target's archive, as the script does:

```sh
nix develop path:./nix#android --command bash -c \
  'LK_CUSTOM_WEBRTC=$ICEBREAK_ANDROID_WEBRTC_AARCH64 cargo check --locked --profile fast --target aarch64-linux-android -p icebreak-core'
```

`scripts/build-android [--final | --test | --beside [--final]] [arm64-v8a|x86_64]...` builds an APK for each
ABI into `dist/android/`, from the same shell, named
`Icebreak-VERSION-android-arm64.apk` or `…-x86_64.apk`. It is debug-signed
unless the environment names the release key, and takes its version and
`versionCode` from Cargo.toml and the commit
([Android and iOS](packaging.md#android-and-ios)). It builds Rune's
packager once (`cargo install` of the pinned `rune-cli` revision, into
`target/rune-cli`), and runs `rune android build` for `crates/icebreak-mobile`:
that compiles the crate and the resources in `res/` (with `aapt2`), dexes Rune's
Kotlin host and `android/src`
(`IcebreakActivity`, which hands the app's folder and context to Rust through
JNI before Rune starts), and aligns and signs the APK. The script then dexes
LiveKit's `libwebrtc.jar`, the Java half of libwebrtc, and the classes of
`rustls-platform-verifier-android` (the Java half of the TLS certificate
verifier, from the pinned AAR the script downloads once into
`target/rustls-platform-verifier/`, checked against a SHA-256) into one more
`classes` file each (`packaging/android/add_dex.py`; `rune android build` takes
no extra jars) and signs again with the same key. `IcebreakActivity`'s
`initialize` hands the verifier the application's context
(`android::certificate_verifier`); without both halves the first TLS
connection panics. Android's revocation checks fetch over HTTP, which an app
refuses by default and reports as a revoked certificate, so the manifest
points `networkSecurityConfig` at `res/xml/network_security_config.xml`, the
AAR's list of the CAs' revocation hosts (copy it again when the version
moves). The build is Cargo's release profile without LTO, as `fast` is to the
desktop's; `--final` uses the release profile itself.
`rune android build` makes the debug key in `target/android-<abi>/android/`, so
APKs built on two machines don't install over each other.

The launcher icon (adaptive, with a monochrome layer for themed icons) and the
status bar's icon are vector drawables in `res/`, which
`scripts/make-android-icon` draws from `assets/icons/app/icon.svg`. Rune's
notifications would take the launcher icon, which the status bar draws as a
white square, so the app hands them the status bar's
(`IcebreakActivity.statusIcon`).

The APK is mostly `libicebreak_mobile.so`. `build.rs` links it for 16 KB memory
pages, with its relocations packed and identical functions folded. It goes into
the APK compressed (`compress_native_libs`, which the packager applies to the
DEX files too), and Android unpacks it once, at install. So the file a person or
Obtainium downloads is under half as big, and the app takes more storage than
it would with the library stored uncompressed and mapped from the APK. Cold
start is the same either way, since both map the library from storage. R8
(`--minify`) stays off: it could take at most the few MB of DEX, and the Java
that native code looks up by name would each need a rule to survive it.

`icebreak-mobile` registers Discord, Fluxer and Matrix. It hands the networks
the Android Keystore for their logins (`icebreak_model::secrets`), since
`keyring` has no store there. It builds without the desktop:
`icebreak_rune::Options::desktop` is `Nothing`. Both it and `icebreak-rune` leave out the features of Rune a
phone has no use for (X11, Wayland, the browser, spell checking, devtools; the
list is in `icebreak-rune`'s `Cargo.toml`, and Cargo unions features, so each
names the same one), and `icebreak-rune`'s `shell` module does nothing there for
the three desktop calls the window makes (idle time, the taskbar badge and the
desktop id). What weighs the APK is `libicebreak_mobile.so`: libwebrtc's and
Rune's code. FFmpeg isn't in Android's libwebrtc, so `icebreak-media` builds
`native/decode.c` without it there, for libvpx's VP8, and links
`native/no_ffmpeg.c` for the video file reader's functions, which read
nothing: the phone's own decoders play video
([on a phone](client/video.md#on-a-phone)). A shared
screen goes from Android to the phone's encoder
([Go Live](discord/go-live.md#on-android)).

On Android it has the `plugins` feature. Their helper is a program of its own,
which `scripts/build-android` builds for the phone and
`packaging/android/add_program.py` puts into the APK as `libicebreak_plugins.so`:
an app may start programs only from the folder its native libraries are unpacked
to, and only files named like one are unpacked. `IcebreakActivity` passes its
path in `ICEBREAK_PLUGINS`, and the app's cache folder as `TMPDIR`, where a
plugin is fetched to. It adds 7 MB to the APK and 18 MB to the installed app, and
runs only while a plugin does.

Matrix calls aren't offered on phones: the app ended on Android as a call
opened the microphone. A voice channel is listed there as an ordinary room, to
read and write in (`CALLS` in `icebreak-matrix`'s `chat/room.rs`). The call
engine is still in the APK.

`icebreak-rune` has the `desktop` cfg (its `build.rs`: every target but Android
and iOS) for what only a desktop has: the tray, single instance, the crash
dialog and starting at sign-in. `directories` gives no data folder on Android,
so `IcebreakActivity` passes `filesDir` to `icebreak_core::set_default_directory`
before anything asks for `default_directory`; `pictures_directory` is `None`
there.

Android can make the app a new activity in a process that is still running:
after Back on Android 11 and older, or when it reclaims only the screen. Both
`IcebreakActivity.initialize` and the app's start run again then, so what a
process takes once (`ndk-context` and the TLS provider) is set the first time
only.

`scripts/test-android [--apk PATH] [--out DIR]` runs the app on a headless
emulator against `testing/fake_discord.ts`. It builds the test APK (unless
`--apk` names one), enters `nix develop path:./nix#android-emulator` (the
emulator, an x86_64 Android 35 AOSP system image and Bun), makes an AVD under
`target/android-avd` with a phone's screen (1080x2400 at 420 dpi), installs the
APK and walks it through signing in with the fake's token (sent with the
on-screen keyboard's Go), opening a server, sending two lines from the
on-screen keyboard with the send button, sending from a hardware keyboard with
Shift+Enter and Enter while the on-screen one is up, leaving the channel with
two presses of Back, choosing the light theme and reopening the app as a new
activity in the same process, and playing the fake's video clip, in the column
and full screen, with the emulator's software decoders, which the run allows
(its picture stays blank: the emulator's Vulkan can't import a decoder's
buffers). Last comes a call (`testing/android_call.py`): it joins the fake's
voice channel, answering the microphone's prompt, unmutes, goes Home and locks
the screen, mutes and unmutes from the notification, taps it to come back to
the same activity, takes a phone call, leaves from the notification, joins
again, shares the whole screen from Android's dialog, plays a tone in another
app, turns the phone, changes the stream and stops it
(`testing/android_screen.py`), and swipes the app away while it shares once
more. During the call it
checks with `dumpsys` that the service (of the microphone's type), the
notification, the wake and Wi-Fi locks, the communication mode, the audio focus
and a playing voice stream are held, and after leaving each way that none is,
and that voice still reaches the fake while the screen is locked. It
taps the notification's buttons by the red Hang up's colour, since
`uiautomator` can't read a shade with a call's ticking clock. It checks that
the token's field and the composer are above
the keyboard, that the window is at 100% zoom and that the log holds
no crash, and writes a screenshot of each step,
`report.json`, the logcat, the fake's log and the emulator's to
`target/android-test/` (on a failure also `failure-tree.json`, what was on
screen).

Around those steps `testing/android_share.py` walks
[sharing, links and pictures](client/sharing.md) with `adb shell am start` and
Android's own screens (read with `uiautomator`): a share before signing in,
`icebreak:` links, shared text with the app in the background, one shared
picture, two from the Files app, addresses of the app's own files (which must
be turned away), a share and a link with the app closed, the share sheet for a
message and a picture, the photo picker and the camera app.

Before the call `testing/android_plugins.py` installs `plugins/ping` from its git
address. `testing/git_https.py` serves the repository over HTTPS with an
authority made for the run: the fetch must be refused until the phone trusts it.
The plugin is then reviewed, installed and turned on, `/ping` must answer without
sending anything, the helper's sandbox is checked from inside, and after the app
is killed the plugin must answer again with no question about a crash.

It needs KVM and 5 GiB of free memory; the guest has 1.25 GiB and, where
`systemd-run --user` works, is held to 3 GiB of memory (it swaps past that). It is shut down when the
run ends. The fake reaches the guest through `adb reverse`, and a call's voice,
which is UDP, over the guest's network to the emulator's name for this machine
(`10.0.2.2`, which the fake is told to announce with `--voice-address`). A
firewall in the guest (the run takes root to set it, then drops it, as Android
passes no file's read grant on from root) rejects everything but
loopback and UDP to that address, so nothing leaves the machine. The emulator
runs without sound: the run shows the voice connection, not anything heard.
adb loses the emulator for a second now and then, and forgets the ports passed
through it; `Device.relink` passes them through again and the run goes on.

The same command then runs `testing/android_networks.py`, which writes to
`networks/` in that folder. First (`testing/android_password.py`) it signs in to
the fake Discord with an email address and a password, its captcha over the
window for longer than Android lets a background process run, and an
authenticator's code. For Matrix (`testing/android_matrix.py`) it makes
two accounts on the homeserver of `scripts/test-stack up`, and skips Matrix,
saying so, where none answers: it signs in on the phone, reads a space's room
and a direct message, opens a picture, sends, reacts, opens a voice channel and
finds no call offered, kills the app, links the fake's Discord account beside it
and signs out of Matrix, which stays signed out after another kill. For Fluxer
(`testing/android_fluxer.py`) it starts `testing/fake_fluxer.ts` and does the
same with one account. Both check that no password or token is in the app's
files or the log. `--only password`, `--only matrix` or `--only fluxer`, on the script itself,
runs one.

`scripts/build-android --test` makes that APK, named `-test`: the manifest is
made debuggable and Rune's `tooling` feature is on. `IcebreakActivity` takes
`ICEBREAK_DISCORD_TEST_SERVER`, `ICEBREAK_DISCORD_TEST_UNLINKED` (start
signed out) and `ICEBREAK_FLUXER_TEST_SERVER` as string extras and sets them as
environment variables before the library loads, and Rune's inspect socket opens
with the extra
`dev.rune.INSPECT_SOCKET`, which is how `testing/android_session.py` reads the
screen. It taps (the on-screen keyboard's keys for the message) and types with
`adb shell input`. The extras and the socket do nothing in an APK that isn't
debuggable, which every other build is, and such a build has no inspect socket
in it at all.

`scripts/build-android --beside arm64-v8a` makes a test APK for a phone that has
Icebreak on it: "Icebreak sample", an app of its own (`dev.icebreak.sample`),
which takes nothing from the installed one. `testing/phone.py` drives it on a
phone connected by USB, against `testing/fake_discord.ts`: it installs it, signs
in, taps and swipes, takes screenshots, and measures. `frames` counts the frames
that came late while a finger scrolled, and `cold` times a start. It touches no
other app, and takes a screenshot only while the sample is in front. With
`--final` too the sample is optimized as a release is: measure that one.

```sh
nix develop path:./nix --command testing/phone.py start -- --channels 80 --authors 20
nix develop path:./nix --command testing/phone.py frames 'swipe 200 250 200 600 100' 'sleep 1'
nix develop path:./nix --command testing/phone.py stop --remove
```

`testing/phone_profile.py` reads a simpleperf recording of it and says what ran
in the late frames.

`testing/android_install.py`, on the same emulator, takes release APKs: it
installs `--older`, updates it with `--apk`, checks that the older one and an
APK of another key (`--foreign`) are then refused, screenshots the launcher
icon plain and themed, and measures each APK's installed size and cold start
(`--compare LABEL=APK` adds more), with the file cache dropped. It runs in the
`android-emulator` shell, with `--out`:

```sh
nix develop path:./nix#android-emulator --command python3 testing/android_install.py \
  --older OLD.apk --apk NEW.apk --foreign OTHER-KEY.apk --out target/android-install
```

CI type-checks the Android crates for aarch64 (`scripts/check-android
aarch64`) after Clippy, on the same runner. It doesn't run the emulator.

A call goes on in the background and behind a locked screen
([calls](client/calls.md#in-the-background)): `CallService.kt` is its
foreground service and `CallAudio.kt` its audio, driven by
`src/android_call.rs`. cpal can't say what its AAudio streams are for, so the
library is linked with `--wrap=AAudioStreamBuilder_openStream`, and
`src/voice_streams.rs` marks the streams a call opens as voice communication.

A process has about 128 `pthread_key_t`s, Rust takes one for each
`thread_local!` on Android, and a call with the microphone open passed that,
which aborts the app (`out of TLS keys`). So the library is linked with
`--wrap` for the four `pthread_key` calls (`build.rs`), and `src/tls_keys.rs`
keeps every key made in it, Rust's and libwebrtc's, in one of the system's.

What isn't there yet: outside a call the app does nothing in the
background. Logins are kept in the Android Keystore through Rune's credential
store (`docs/sessions.md`), which is part of Rune's `desktop-shell` feature, so
a phone's build keeps that on; the lean feature set leaves out the rest.

## iOS

The iOS app is `crates/icebreak-mobile` as a program of its own: `src/main.rs`
calls `ios::start`, which hands the main thread to Rune's UIKit shell. It is
the same window as Android's, with the same lean set of Rune's features, and it
keeps its data in its sandbox's `Library/Application Support` and its logins in
the Keychain, through Rune's credential store.

`scripts/build-ios [--final] [--ipa] [device|sim]...` builds it on a Mac that has Xcode
and rustup's `aarch64-apple-ios` and `aarch64-apple-ios-sim` targets, into
`dist/ios/<target>/Icebreak.app`, for both without arguments. It downloads
LiveKit's iOS libwebrtc into `target/ios/webrtc/`, checked against a SHA-256,
builds the `icebreak-ios` program (behind the `ios-app` feature, so no other
platform's build links it) with the `fast` profile, or the release one with
`--final`, and bundles it with the pinned Rune's `scripts/ios-app`,
`crates/icebreak-mobile/ios/Info.plist`, whose minimum is iOS 15, and the icon
`scripts/make-ios-icon` draws. The device app is unsigned: it installs on an
iPhone only once something signs it, and `--ipa` packs it for AltStore
([Android and iOS](packaging.md#android-and-ios)). The simulator's is signed ad
hoc, with no account.

The simulator needs an Apple silicon Mac: libwebrtc has no x86_64 simulator
build. It needs a GPU for Metal as well, so a virtual machine without one can
build the app and not run it. To run it against the fake Discord, boot a
simulator and start the app with the fake's address, which the simulator
reaches on the Mac's loopback:

```sh
bun testing/fake_discord.ts --port 18400 &
scripts/build-ios sim
xcrun simctl boot "iPhone 17"
xcrun simctl install booted dist/ios/sim/Icebreak.app
SIMCTL_CHILD_ICEBREAK_DISCORD_TEST_SERVER=http://127.0.0.1:18400 \
  xcrun simctl launch --console-pty booted io.github.desicebreak.Icebreak
xcrun simctl io booted screenshot shot.png
```

A phone encodes and decodes video in hardware, and only VP8 in software, so
Icebreak builds neither x264 nor dav1d for iOS, and has no hardware codecs there
yet: its only video codec is libvpx's VP8. It tells Discord so, offering to
receive VP8 alone, and `icebreak-media` builds `native/decode.c` without FFmpeg
(`native/no_ffmpeg.c` has the video file reader's functions, which read
nothing). There is no screen or camera capture, so a call offers neither. Matrix calls
aren't offered, as on [Android](#android).

The program still contains a dav1d: LiveKit's iOS libwebrtc compiles one in, and
its Objective-C AV1 decoder refers to it, so the linker keeps it. Nothing in
Icebreak calls it. Leaving it out takes a libwebrtc built without it.

What isn't there yet: video files, and a watched stream's pictures in any codec
but VP8 ([on a phone](client/video.md#on-a-phone)); the `AVAudioSession` a
microphone needs; and anything in the background.

`.github/workflows/ios.yml` runs by hand.

## macOS

Icebreak builds for `x86_64-apple-darwin` and `aarch64-apple-darwin` with plain
Cargo on a Mac that has Xcode (or its command line tools), rustup, `nasm` and
`protoc` (set `NASM` and `PROTOC` if they aren't on the PATH): `cargo build
--release --no-default-features --features desktop,discord,plugins`. The
`webrtc-sys` build downloads libwebrtc for the target and links the system
frameworks. `packaging/macos/package.sh` does this for both architectures and
makes the app; see [macOS app](packaging.md#macos-app). The window's tray,
notifications, clipboard and starting at login are Rune's, which has macOS code
for each; where a desktop module of the program itself (idle time, keybinds) has
none, it has a stand-in that does nothing, in the same file as the Linux and
Windows ones, and `.cargo/config.toml` allows the dead code that leaves there on
macOS.

Only a Mac proves a macOS change: the Nix shells have no Apple SDK, so on Linux
`cargo check --target x86_64-apple-darwin` stops at the C dependencies' build
scripts. (Pointing the `cc` crate at a stand-in compiler that writes empty
objects, and `xcrun` at a made-up path, gets it as far as type-checking the Rust
code, which finds a `cfg` that leaves out macOS; it links and runs nothing.)

## Logs

Icebreak logs its own operational events at info level and above, including Matrix
session storage notices. Dependency logs are disabled on purpose, because they
can expose authentication data or message content. Icebreak ignores `RUST_LOG`.
`ICEBREAK_LOG=debug` turns on Icebreak's own debug logs
(`crates/icebreak-core/src/logging.rs`), and naming some of Icebreak's
targets, separated by commas, turns on only theirs, such as
`ICEBREAK_LOG=icebreak_discord::voice_presence` for who is in voice.
Typed text never enters the log. Future errors must use fixed event
names and safe classifications rather than raw protocol responses or SDK Debug
output.

In a terminal the log is coloured: times are the computer's own, `icebreak_`
is left off the targets, and warnings and errors stand out. `NO_COLOR=1` turns
that off, and it's off on Windows, when piped, and in the file, which keeps
whole UTC times. What VA-API and Mesa print each time a stream worker loads
them (`logging/console.rs`, `chatter`) is left out, unless `ICEBREAK_LOG` is
set to `debug` or to targets. On an x86 computer Icebreak doesn't load Mesa's driver
for Mali, which prints errors at each start, unless `VK_LOADER_DRIVERS_DISABLE`
says otherwise.

**Settings → Advanced → Log** shows the last 32 KiB of `icebreak.log`
and refreshes it while Advanced is open. Log entries are colored by level.
**Copy** copies the displayed text. **Clear** empties `icebreak.log`.
Choose **Info**, **Error**, or **None**. Every build, stable included,
defaults to **Info**, so a bug report comes with a log. An explicit
`ICEBREAK_LOG` overrides the default until a level is saved. **None**
immediately stops desktop log output to the file and console, including output
from existing stream workers. Workers set their own verbosity at launch. After 2,000 lines,
the next entry starts the file over. An existing file larger than 4 MiB also
starts over when opened for logging.

If the desktop main thread panics or the desktop stops with an error, Icebreak
saves a text report in the data directory's `crash-reports` folder and shows
a dialog. The GitHub button opens the bug report form. Review the local file
for private data before adding any details to the issue. If the data directory
is inaccessible, Icebreak tries the system temporary directory.

## Initial resource measurement

After a `measure` build with the release's features (see
[Networks](#networks)), open `target/measure/icebreak` inside the Nix shell;
measure `release` only for the shipped build's absolute numbers. Leave it
inactive for at least 15 seconds, then sample its PID on Linux.
`scripts/ui-session` writes the PID of the Icebreak it runs to
`.local/ui-session/icebreak.pid`.

```sh
scripts/measure-process PID --seconds 30
```

The JSON reports mean and peak RSS, mean PSS, CPU use relative to one core,
and GPU engine counters when the driver exposes them through `/proc/PID/fdinfo`.
An unavailable GPU metric is reported explicitly. Record hardware, account and
room counts, renderer, build mode, warm-up, window size and activity alongside
the output.

## Local backend

Synapse and the authorization service communicate over an internal TLS listener
using a throwaway self-signed certificate. LiveKit and authorization share a
network namespace, and use the same signaling port inside and outside Docker.
Authorization uses the standalone `/get_token` mode from lk-jwt-service 0.7.0.
Icebreak's native experiment sets the local authorization fallback explicitly,
because this stack does not advertise a production RTC discovery endpoint.
See [sessions](sessions.md) for credential storage and headless sign-in.

The service only allows the local `synapse` homeserver to create SFU rooms. This
does not establish a production friend-group or room-membership access policy.
That policy remains part of the encrypted calling experiment.
