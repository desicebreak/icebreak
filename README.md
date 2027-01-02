<p align="center">
  <img src="assets/icons/app/icon.svg" width="112" height="112" alt="">
</p>

<h1 align="center">Icebreak</h1>

<p align="center">
  <b>A native Discord client that doesn't keep you waiting.</b><br>
  Written in Rust. No browser engine inside.
</p>

<p align="center">
  <a href="https://github.com/desicebreak/icebreak/releases"><b>Download</b></a>
  &nbsp;·&nbsp;
  <a href="#build-it-yourself">Build it</a>
  &nbsp;·&nbsp;
  <a href="docs/discord/README.md">What works</a>
  &nbsp;·&nbsp;
  <a href="CONTRIBUTING.md">Contribute</a>
</p>

<p align="center">
  <img src="assets/images/icebreak.png" alt="A server in Icebreak: its channels on the left with four people in a voice channel, #general with pictures, a reply and reactions in the middle, and the members on the right">
</p>

Icebreak talks to Discord directly and draws its own window with
[Rune](https://github.com/anomalyco/rune). It runs on Linux, Windows, macOS,
Android and iOS, and it's meant to be a complete client, not a light one.

> [!WARNING]
> Discord's terms don't allow third-party clients. Bans for using one are
> uncommon, but they happen. If losing your account would be a disaster, don't
> link it here or to any other third-party client.

## What it's about

**Responsiveness first.** A click, a send or a scroll never waits so that
something else can be smaller or simpler. Icebreak gets what you're likely to
open before you open it: the DMs and channels in view, unread ones first, and
whatever your pointer rests on, each with its first page of messages and their
pictures. Messages it has seen before show from disk while it catches up.

**Empty space is wasted space.** If you know Discord, you know where things are.
But where a wide window leaves room, Icebreak uses it: friends, settings and
profiles spread over columns instead of down a narrow strip.

**Code that stays workable.** The app is split into small crates, with rules about
which may depend on which that every check enforces, and source files are kept to
600 lines. The tests run against a [fake Discord](docs/discord/fake.md), never the real one.
[Architecture](docs/architecture.md) has the map.

## What it does

- **Messages:** replies, edits, reactions, forwarding, pins, threads, forums,
  polls, files, stickers, voice messages, bookmarks and reminders, search with
  Discord's filters, and apps' commands, buttons and forms.
- **Calls:** voice channels and DM calls, cameras, and Go Live with sound. Noise
  suppression, echo removal, a voice gate, push-to-talk, the soundboard, and a
  volume for each person. [More](docs/voice.md)
- **People:** friends, group DMs, full profiles with their decorations, several
  accounts, game activity, Rich Presence and Spotify. [More](docs/discord/people.md)
- **Servers:** roles, members, invites, emoji, bans, the audit log, and channels
  with their permissions. [More](docs/discord/server-settings.md)
- **Favorites and GIFs:** Discord's favorites, kept in step with your account,
  and your favorite GIFs kept on disk.
- **Themes:** a set to choose from, a creator to make your own, and more to
  install from the [marketplace](https://github.com/desicebreak/marketplace)
  or a link. [More](docs/themes.md)
- **Plugins:** written in TypeScript and run in a process of their own. Each asks
  for the permissions it needs when you install it; iOS has none.
  [More](docs/plugins/README.md)
- **Other networks:** [Matrix](docs/matrix) and [Fluxer](docs/fluxer), in the
  same window.
- **Languages:** English and 18 translations. [More](docs/i18n.md)

Not there yet: Activities, and renaming or recolouring server folders.
[The Discord page](docs/discord/README.md) keeps the full list.

## Install

Builds are on the [releases page](https://github.com/desicebreak/icebreak/releases).
They're nightlies for now, marked **Pre-release**, so expect a rough edge here and
there.

| System | File | |
| --- | --- | --- |
| Windows 10 and 11 | `windows-x64-setup.exe` | Installs for you only. It isn't signed, so SmartScreen may ask: **More info**, then **Run anyway**. |
| Windows, portable | `windows-x64.zip` or `windows-arm64.zip` | Extract it and run `icebreak.exe`. |
| Linux | `x86_64.AppImage` | Needs glibc 2.39 or later. Make it executable and run it. |
| Arch Linux | `x86_64.pkg.tar.zst` | `sudo pacman -U FILE` |
| macOS 13 or later | `macos-universal.zip` | Not notarized, so macOS asks before it opens. See [the macOS app](docs/packaging.md#macos-app). |
| Android 8 or later | `android-arm64.apk` | |
| iOS 15 or later | `ios-arm64.ipa` | Through AltStore or SideStore; [this source](https://github.com/desicebreak/icebreak/releases/download/altstore/nightly.json) keeps it up to date. |

With Nix: `nix profile add github:desicebreak/icebreak#icebreak`. The
[binary cache](docs/building.md#nix-binary-cache) saves building it.

To sign in, scan the QR code with Discord on your phone (**Settings → Scan QR
Code**).

Coming from Yapfast? Your settings and accounts [carry over](docs/legacy.md).

## Your account and your data

- Icebreak has no server of its own. It talks to Discord, or to your Matrix or
  Fluxer server, and pictures load from where they're hosted.
- With the QR code, Icebreak never sees your password. The login is kept in your
  system's credential store and goes only to Discord.
- It sends no analytics and no crash reports. It looks for updates only if you
  turn that on in **Settings → About**.

## Build it yourself

On Linux, [Nix](https://nixos.org) brings the right Rust and libraries:

```sh
# Try the window without an account
nix develop path:./nix --command cargo run --locked --profile fast -- --preview

# The whole app
nix develop path:./nix --command cargo run --locked --profile fast
```

On Windows, install the [prerequisites](docs/building.md#windows), then run
`cargo run --locked --profile fast` in Developer PowerShell for VS.
[Building](docs/building.md) covers the phones, building without Nix, and
packaging. [Contributing](CONTRIBUTING.md) covers the checks, and
[Measurements](docs/measurements/README.md) how memory and CPU are measured.

Much of Icebreak is written with AI models.

## Credits

Icebreak began as a fork of [Yapfast](https://github.com/yapfast/yapfast) and has
gone its own way since. It stands on
[Rune](https://github.com/anomalyco/rune), [LiveKit](https://livekit.io) and
WebRTC, [matrix-rust-sdk](https://github.com/matrix-org/matrix-rust-sdk) and
[DeepFilterNet](https://github.com/Rikorose/DeepFilterNet), and it couldn't speak
to Discord without [Discord Userdoccers](https://docs.discord.food).

Icebreak is free software under the [GNU GPL](LICENSE), version 3 or later. Builds
with Matrix also include MatrixRTC libraries under the AGPL.

<sub>Icebreak isn't affiliated with or endorsed by Discord Inc. Discord is a
trademark of Discord Inc.</sub>
