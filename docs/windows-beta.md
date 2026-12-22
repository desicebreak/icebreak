# Windows

The portable packages target x64 (Intel/AMD) and ARM64 PCs running Windows 10
or 11.
It comes in two flavours. The release is Discord-only; the full preview, the
default build, adds Fluxer and Matrix, with the homeserver prefilled as `https://matrix.org` and editable,
and goes out as a separate pre-release. Both install as the same app, so
installing one replaces the other, and both keep one data folder.

## Run the package

`target/dist/discord` holds the release's portable ZIPs and x64 installer,
`Icebreak-VERSION-windows-x64-setup.exe`; `target/dist/full` the preview's,
`Icebreak-VERSION-full-preview-windows-x64-setup.exe`. There's no ARM64
installer; ARM64 PCs take the ARM64 ZIP. The installer needs no administrator
rights: it installs for the current user into `%LOCALAPPDATA%\Programs\Icebreak`,
adds Icebreak to the Start menu, optionally to the desktop, and starts it when
the person signs in unless they untick that. Settings → Window turns that
on and off later ([the tray](tray.md#starting-at-sign-in)). Uninstalling,
from Settings → Apps, removes the program and the sign-in entry and keeps the
data folder. Neither is signed, so SmartScreen warns before either runs.

For the ZIP:

1. Copy `Icebreak-VERSION-windows-x64.zip` or
   `Icebreak-VERSION-windows-arm64.zip` to the tester's PC. The Matrix preview
   adds `-full-preview` after the version.
2. Extract the whole ZIP, then double-click `icebreak.exe` in the extracted folder.
3. Link Discord by its QR code, or, in the full preview, sign in with a Matrix or Fluxer
   account. Matrix voice needs a homeserver that offers MatrixRTC (see
   [voice](voice.md)).
4. Open an encrypted room for text, or a voice channel for voice.

The package needs no Rust or Visual Studio installation. It includes the native
media code and both renderers. Opened from Explorer, Icebreak shows only its
window and writes its diagnostics to `icebreak.log` in its data folder,
`%LOCALAPPDATA%\Icebreak\Icebreak\data`, or the `--data-dir` folder. The log
grows across starts and starts over past 4 MiB. Started from a console, as
`run-icebreak.cmd` does, Icebreak writes there instead. If it closes immediately,
run `run-icebreak.cmd` to keep the error visible. `run-icebreak.cmd --renderer
gpu` or `--renderer software` picks the renderer for one start; see [Rendering
on Windows](#rendering-on-windows).

Passwords, recovery keys and saved sessions are excluded from the package.
Session secrets use Windows Credential Manager. Encrypted SDK stores live under
the user's application-data directory. Keep the first verified session while
device verification and recovery are being tested.

The executable's application manifest requests the
[Windows segment heap](https://learn.microsoft.com/en-us/windows/win32/sbscs/application-manifests#heaptype).
Windows 10 version 2004 and later support this setting. Older builds use
their default heap.

In Task Manager's **Processes** tab, the process row uses Icebreak's name and
the icon embedded in the executable. The window listed under it can show the
application icon chosen in Settings → Window.

## Rendering on Windows

Icebreak draws on the GPU, and falls back to Rune's own CPU painter by itself
when no GPU starts. "Render with the GPU" in Settings → Advanced turns the
GPU off from the next start, and `--renderer gpu|software` chooses for one
start; see [the window](client/window.md#building-and-running).

## First two-machine check

With Alice signed in on Linux and Bob on Windows:

1. Exchange messages in general and confirm they survive restarting Icebreak.
2. Alice joins Lounge, stays muted and waits. Bob joins later and should see Alice.
3. Choose microphone and speakers in the voice settings. Use headphones.
4. Unmute both people and confirm each can hear the other.
5. Check mute, deafen, leaving, and rejoining. Browse general while voice stays connected.
6. Choose a camera in the voice settings, try "Test video", then turn the camera
   on in Lounge. Each should see the other's camera. Restart Icebreak and check the
   camera is still chosen.
7. Record Windows version, GPU/driver, audio devices, cameras, input/copy/paste behavior,
   window resizing, and any error text. Never include passwords or recovery keys.

## Discord voice on Windows

Discord voice, the input meter and the Discord input sensitivity meter,
ringing, Icebreak's sounds, and a watched stream's or a video's sound use WASAPI
on Windows, in `crates/icebreak-audio/src/audio_io/wasapi.rs`. Each stream is
shared-mode and event-driven: the audio engine converts between Icebreak's 48 kHz
and the device's format, and reading or writing waits for its event on the
thread that already did the reading or writing on Linux, copying straight
between Icebreak's buffers and the engine's. WebRTC's Windows device module names
each device by its endpoint id (`{0.0.0.00000000}.{…}` for speakers,
`{0.0.1.00000000}.{…}` for microphones), so the chosen device opens directly
by that id; none is the console default. Go Live's sound is in
[Go Live on Windows](#go-live-on-windows).

Microphones open in raw mode (`AUDCLNT_STREAMOPTIONS_RAW`, through
`IAudioClient2::SetClientProperties`), which skips the effects Windows and the
sound driver run on them: what Sound settings calls "device default effects"
or "audio enhancements", often the driver's own noise suppression or
beamforming. Under Icebreak's suppressor they muffled a voice that Discord's
client left clear. A device without raw mode opens with its effects. Settings ›
Voice's "Let Windows process your microphone in Discord calls"
(`windows_microphone_effects`, off unless turned on, shown on Windows only)
keeps them, for a laptop microphone that needs its driver's beamforming; a
call's microphone opens again within 2 s of the switch. Matrix calls record
through LiveKit's WebRTC, which opens the microphone itself, with the effects.

A Discord call's threads join MMCSS tasks, the microphone's "Audio" and the
call's and speakers' "Pro Audio", and while the call goes on the process opts
out of power throttling and asks for a 1 ms timer; see
[Voice](discord/voice.md#playing-what-others-say). Whether that keeps the
microphone whole on a weak processor sharing its screen through x264, with
Icebreak's window minimized, needs checking on real Windows.

Wine's capture starts 0.3–1 s after it's opened, so the first moments a
microphone hears are lost there. Real Windows needs checking for that, along
with Bluetooth headsets, a device unplugged during a call, a default device
changed during a call, exclusive-mode applications, and whether the
communications ducking setting turns other sound down during a call. Wine has
no microphone effects, so raw mode, and a device without it, need checking on
Windows too.

## Go Live on Windows

Sharing, watching and playing a video run in the stream worker, as on Linux:
Icebreak starts its own executable with `--stream-worker`, which writes its logs
where Icebreak does: Icebreak's console, or Icebreak's log file. On x64 a watched
stream decodes on the graphics card, and its pictures reach the window in
shared textures ([how](client/video.md#watching-a-stream-on-windows)). Other
video frames reach
the window through a temporary file both processes map. Windows won't delete
a mapped file, so there Icebreak creates it with `FILE_FLAG_DELETE_ON_CLOSE` and
`FILE_ATTRIBUTE_TEMPORARY`, which keeps it in memory while it fits, and
Windows removes it once both processes close it. On Linux it's still unlinked once the worker has it open.

Windows has no screen sharing dialog for Icebreak to use, so the share menu
lists what there is to share above the resolution: the screens as pictures, two
to a row, named "Entire screen" (or "Screen 1", "Screen 2", … with several),
then each window with a title. Icebreak's own windows aren't listed. libwebrtc's
capturers make the list, on a short-lived thread as the menu opens, and the
worker finds the picked one by its id. The menu opens with the screens' names;
their pictures come from a worker job (`Job::Glance`) that takes one frame of
each screen, scaled down to its card, and exits, so capturing them takes memory
only until they're in. A window closed after it was listed ends sharing with
"That screen or window is gone." Without a pick, Icebreak shares the first
screen.

When sharing an entire screen, libwebrtc draws the Windows pointer into the
captured frames before Icebreak previews or encodes them. The worker works in
the displays' own pixels (per-monitor DPI aware), so on a scaled display the
pointer is drawn where it is.

Go Live's sound comes from WASAPI process loopback: one stream of everything
Windows plays except Icebreak's own process tree, the Icebreak window and its
workers. It needs Windows 10's 2004 update or later. Unlike Linux, where
each application is heard on its own and Discord's own client is left out,
Windows mixes every other application into one stream and can leave out only
Icebreak. Where Windows refuses process loopback, Icebreak shares without sound and
logs why, as it does on Linux without a PulseAudio server.

The stream's H264 goes to NVIDIA's NVENC, then AMD's AMF, through FFmpeg in
`crates/icebreak-media/native/hwenc.c`, while "Encode streams with the GPU" is
on, and to x264 when neither opens or the setting is off. Intel graphics
encode with x264 on Windows. Where the card encodes AV1 or H265, the stream
offers those first, in the same way. The camera always uses x264. AMF has
run on AMD hardware only in a test of `native/hwenc.c` on its own, on an
RX 7900 XTX. [Encoding on the GPU](discord/go-live.md#encoding-on-the-gpu) has
the rest.

Real Windows needs checking for: the window list's contents and titles,
sharing a window that's minimized, moved to another screen or closed while
shared, screens on mixed-DPI setups, Windows Graphics Capture's yellow
border, process loopback hearing other applications and leaving out Icebreak's
own voices, AMF on an AMD card in a whole Icebreak (AV1 on an RX 7000 or
newer), and the worker's start-up time from a
packaged build.

### HDR screens and capture on the graphics card

With "Encode streams with the GPU" on and an NVIDIA card, a shared screen or
window is captured, scaled, tone mapped and encoded without leaving the card
([how](discord/go-live.md#sharing-on-the-graphics-card-on-windows)). None of
it runs under Wine, which has no NVENC: only a real Windows PC tests it. Check
there:

1. Share an SDR screen, then an HDR one with HDR on in Windows. The Stream
   tab's "Captured" row should say "on the GPU", with "HDR" for the second,
   and "Encoder" should say NVENC.
2. A viewer should see the HDR screen with the same brightness and colours as
   an SDR one: white windows white, not washed out or blown out, and dark
   scenes not crushed. Move Windows' "SDR content brightness" slider while
   sharing; the viewer's picture should stay the same.
3. Share a window, resize it, move it between the two screens, and switch
   between a screen and a window while live.
4. Turn HDR off and on while sharing.
5. Compare the processor use of the worker with "Encode streams with the GPU"
   off.

If anything is wrong, send `icebreak.log`: the share says which path it took,
and why it left the card's.

### Watching on the graphics card

A watched stream decodes on the card the window draws on
([how](client/video.md#watching-a-stream-on-windows)). Wine has no Direct3D
video device, so only a real Windows PC tests it. Check there, on each of an
NVIDIA, AMD and Intel card there is to hand:

1. Watch a stream from Discord's own client. It should show, and the Stream
   tab should say "D3D11VA on the GPU", name the card, and say "GPU buffers".
   Compare the worker's and Icebreak's processor use with the released
   build.
2. Colours should match the sharer's screen: greys neutral, black black,
   white white, and no green or purple edges.
3. Watch H.265 and AV1 streams, and a 10-bit or HDR one if a sharer can make
   one (another Icebreak on an HDR screen).
4. Resize the window, move it between screens and, with two cards, between a
   screen on each; minimize it for a minute and restore it. The picture should
   come back within a second or two.
5. Watch two streams at once, then stop and start watching several times: the
   worker's and Icebreak's memory, system and graphics, should settle.
6. Reset the graphics driver (Win+Ctrl+Shift+B) while watching: the picture
   should come back.
7. With "Render with the GPU" off, a stream should say that video needs the
   GPU renderer, unless it comes as VP8.

If anything is wrong, send `icebreak.log`: it names the GPU's decoders and
why a picture didn't decode or show.

## Cameras on Windows

Cameras film through libwebrtc's DirectShow capture; see
[Cameras](voice.md#cameras) for how, and how a camera's id is kept.

Only real Windows can check a real camera through DirectShow's kernel
streaming (MJPEG, YUY2 and NV12, and the capability chosen for 1280×720 at 30
frames a second), that a camera's id survives restarts and replugging, COM on
the threads that list and open cameras, a camera another application is
using, the camera privacy setting turned off, built-in laptop cameras that
only Media Foundation lists, and the memory and processor time a camera
takes.

## The tray on Windows

The notification-area icon is `Shell_NotifyIconW` on a hidden window of the
UI thread; see [the tray](tray.md#windows).

Under Wine, closing the window to the tray and opening it again from the
icon work. A right click reaches Icebreak (`WM_RBUTTONDOWN`, `WM_RBUTTONUP`) and
`TrackPopupMenu` runs, but Wine's Wayland driver never shows the menu,
most likely because its owner is a window that was never shown. Until the
menu closes, its loop holds Icebreak's UI thread, as every Win32 menu does; on
Windows a click anywhere else closes it.

[The tray](tray.md#windows) lists what to check on real Windows.

## Notifications on Windows

Desktop notifications are WinRT toasts, posted through `rune-notify` from a
thread of its own (`crates/icebreak-rune-kit/src/notify.rs`). Windows shows a toast
only from an app ID it knows. Setting one on the process would also have to go
on the Start menu shortcut, or the taskbar would group the window apart from
it, and a portable copy has no shortcut. So each start registers
`io.github.desicebreak.Icebreak` under `HKCU\Software\Classes\AppUserModelId`
instead, with Icebreak's name and the 256-pixel picture from its icon, written
to `notifications\icon.png` in the data folder; uninstalling removes the key.
`rune-notify` writes each author picture to a private folder under the temp
directory. Toasts are silent, since Icebreak plays its own sounds. Real
Windows has not run it yet: check a toast shows with Icebreak's name and
icon, and that a click opens its conversation.

Clicking a toast while Icebreak runs opens its conversation, through the toast's
`Activated` event, for the last 20 shown: as many as the notification center
keeps of an app's. Icebreak registers no COM activator, so a toast clicked after
it quit doesn't start it.

Wine has no toast service: Icebreak logs `starting toasts: 0x80040154` (class
not registered) as it starts and goes on without notifications. The app ID's
registry key and `icon.png` are still written, so that much can be checked
there.

Real Windows needs checking for: a toast's name, icon and picture; a click
bringing the window forward from behind another and from the tray; Focus
assist and Do Not Disturb; and Icebreak in Settings > System > Notifications.

## Rebuild from Linux

On this NixOS host, from the project folder:

```sh
nix develop path:./nix#windows --command scripts/build-windows discord  # Discord release
nix develop path:./nix#windows --command scripts/build-windows          # full preview
nix develop path:./nix#windows-arm64 --command scripts/build-windows discord  # ARM64 Discord release
```

Both flavours build to the same `icebreak.exe`, so each run packages straight
away; the packaging script tells them apart by the Matrix SDK's source paths
and refuses the wrong one. This installs the pinned Rust toolchain's Windows
target, cross-compiles with cargo-xwin and Clang, then packages the executable.
The first run downloads the Microsoft CRT/SDK and compiles the C++ media
bindings.

The Windows Nix shells supply the matching `webrtc-51ef663` archive, LLVM 23,
cargo-xwin, CMake, Ninja, Protobuf and NASM. The x64 shell also supplies Wine
for the Inno Setup EXE. The executable links the C
runtime statically (`+crt-static` in `scripts/release-env`), as WebRTC does,
so it needs no separate Visual C++ runtime DLL.

`scripts/build-windows` sources `scripts/release-env` with the selected MSVC
target before `cargo build --release`. It takes `cargo xwin env`'s environment and
remaps source paths, so a binary people download names no folder of this
machine ([Building](building.md#windows)). Source it the same way before any
Windows binary you hand to someone.

A [one-line WebRTC patch](../vendor/webrtc-sys/README.icebreak.md) also fixes an
MSVC class/struct declaration mismatch, matching the upstream resolution.

The package contains dependency notices, original licenses and build hashes.
The source snapshot, `Icebreak-VERSION-source.zip` (the full preview's
`Icebreak-VERSION-full-preview-source.zip`), sits beside the packages in
`target/dist/FLAVOUR` rather than in them, and goes on the release page with
them, tag `vVERSION` or `vVERSION-full-preview`: `SOURCE.txt` in each package
names that page and `BUILD.json` the snapshot's SHA-256, which the AGPL
dependencies' source offer rests on, so a release's snapshot stays up as long
as its packages do. `SHA256SUMS.txt` in each folder covers the snapshot, the
ZIP and the installer. The notices and `THIRD-PARTY.json` list the
workspace's dependencies, which cover the flavour's. The snapshot holds what
git tracks and the exact upstream source of the AGPL MatrixRTC crates, which
only the full preview links. It excludes `.local`, ignored private material, account credentials, sessions,
logs and the Wine prefixes.

## Native development on Windows

On Windows, use Cargo directly in PowerShell, with the `fast` profile.
Install the [native prerequisites](building.md#windows), then run:

```powershell
cargo build --locked --profile fast
cargo run --locked --profile fast -- --preview
cargo test --locked --profile fast -p icebreak-core history
```

Nix and Wine are not required. The executable is `target/fast/icebreak.exe`.
For Discord development, run against the fake server using the PowerShell
commands in [Contributing](../CONTRIBUTING.md#build-and-test), which also
lists the checks to run before review.

## Cross-build for development from Linux

For work on Windows code from Linux, build with the `fast` profile in the Nix Windows shell,
with cargo-xwin's environment. thorvg-sys's bindgen needs the target that
`scripts/release-env` adds, which `cargo xwin build` would overwrite. That
environment also exports an empty `RUSTFLAGS`, which Cargo takes in place
of the target's own flags, the static C runtime among them; left set, the
link fails on a `RuntimeLibrary` mismatch in webrtc-sys:

```sh
nix develop path:./nix#windows --command bash -c '
  eval "$(cargo xwin env --target x86_64-pc-windows-msvc)"
  unset RUSTFLAGS
  export BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_msvc="$BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_msvc --target=x86_64-pc-windows-msvc"
  cargo build --profile fast --target x86_64-pc-windows-msvc'
```

That builds the full preview; add
`--no-default-features --features desktop,discord,plugins` for the release's
Discord-only build. The executable is
`target/x86_64-pc-windows-msvc/fast/icebreak.exe`. `icebreak.exe --help` and
`--smoke-test` run under Wine without a display; `--audio-devices` lists the
microphones, speakers and cameras Wine sees.

## Test under Wine

Build the test executable without running it, then run it with Wine:

```sh
nix develop path:./nix#windows --command \
  cargo xwin test --no-run --profile fast --target x86_64-pc-windows-msvc -p
  icebreak-core --lib
```

Cargo prints the path,
`target/x86_64-pc-windows-msvc/fast/deps/icebreak_core-HASH.exe`. Run it in its
own prefix, with the usual test filter and flags:

```sh
nix develop path:./nix#windows --command env WINEPREFIX=/tmp/wine-test
WINEDEBUG=-all \
  DISPLAY= WAYLAND_DISPLAY= wine
  target/x86_64-pc-windows-msvc/fast/deps/icebreak_core-HASH.exe frames
```

A new prefix takes `wineboot -i` first. The device tests are `#[ignore]`d;
run each by name with `--ignored`, and give it what its ignore reason asks
for:

- Sound (`audio_io` and `discord_audio` tests): `ICEBREAK_TEST_AUDIO=1`, as
  tests otherwise open no sound device, and `PULSE_SERVER` naming a private
  PulseAudio of null sinks, whose default input hears its default output, so
  nothing reaches real speakers. `a_call_sends_what_the_microphone_hears` also
  needs `bun testing/fake_discord.ts` and `ICEBREAK_DISCORD_TEST_SERVER`.
- Screens and windows
  (`stream_worker::tests::shares_a_listed_screen_and_window`): an X display,
  such as `Xvfb`, with `wine notepad` open on it. Wine's GDI window capture
  gives black windows without a compositor; Windows uses Windows Graphics
  Capture.
- Cameras (`camera::tests::films_a_real_camera`, with `ICEBREAK_TEST_CAMERA`
  naming it): Wine's DirectShow, built without libv4l2, reads only a V4L2
  device that supports `read()` and BGR24, such as a v4l2loopback device fed
  by `ffmpeg -re -f lavfi -i testsrc2=size=1280x720:rate=30 -pix_fmt bgr24 -f
  v4l2 /dev/videoN`. It lists a USB webcam too, which then fails to open.

`audio_io::tests::hears_other_applications` can only show the fallback under
Wine: Wine has no `VAD\Process_Loopback` device, so the capture fails with
"File not found" and sharing goes on without sound. AMF can't open either,
since Wine has no `amfrt64.dll`, so streams encode with x264 there.

## Run the app under Wine

`scripts/ui-session` runs a Windows build through `--bin`, a script that
starts Wine and waits on `wineserver -w`. Start the session from the Windows
shell, which has Wine, with `TMPDIR=/tmp`: the shell's own `TMPDIR` makes the
Wayland socket's path longer than its 108-byte limit.

```sh
nix develop path:./nix#windows --command env TMPDIR=/tmp \
  scripts/ui-session start --discord --desktop --bin /tmp/wine-icebreak.sh
```

There are two ways to show the window, and each misses something:

- Wine's Wayland driver, on the session's Weston: the script unsets `DISPLAY`
  and runs plain `wine icebreak.exe "$@"`. This is enough for most UI checks.
  `wine explorer /desktop=…` fails here with "xdg_surface geometry … is
  larger than the configured fullscreen state", since the desktop's frame
  doesn't fit the kiosk window. Screen capture gets no frames, the preview of
  a share is black, Weston's kiosk shell ignores moves and resizes, and the
  tray's menu never shows. Start the session with `--desktop`: Icebreak's own
  title bar leaves the window frameless, so the kiosk shell sizes it to the
  whole display. Wine then confines the pointer to it, as to any fullscreen
  window, and moving that lock trips an assertion in Weston 14
  (`weston_coord_surface_to_global`). Weston quits, and Wine's Wayland driver
  ends every process with exit code 1 ("Failed to read events from the
  compositor"), a few seconds after Icebreak starts.
- Wine's X11 driver, on a rootful Xwayland inside the session: the script
  starts `Xwayland :58 -geometry 1120x760` (the session's size; not
  `-fullscreen`, which gives 640×480 stretched), then, with `DISPLAY=:58`
  and `WAYLAND_DISPLAY` unset, runs `wine explorer
  /desktop=icebreak,1120x760 icebreak.exe "$@"`. GDI then captures the real
  screen, and the window can be moved, resized and maximized. Stop the extra
  Xwayland by its PID after `scripts/ui-session stop`.

`--renderer gpu` starts the GPU path, which under Wine has only Mesa's
software Vulkan behind it, so it shows the path works but nothing about a
real card. `--renderer software` draws on the CPU whatever the setting says.
To see a GPU that can't start, hide Vulkan from Wine in the script, with
`VK_DRIVER_FILES=/nonexistent.json VK_ICD_FILENAMES=/nonexistent.json`:
no adapter is found, and the window draws on the CPU painter.

## What's open

Most of what this guide describes was checked under Wine, and each section
above ends with what real Windows still needs. Beyond those: text entry,
selection, copy/paste, keyboard focus, resizing, both renderers, restarts,
network interruptions and crashes on a tester's PC; the GPU renderer on real
cards, and its CPU use; what moves while the window is held by its title bar
or resized by a border; and Intel GPU encoding. The packages are unsigned.
