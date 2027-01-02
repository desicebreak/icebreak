# Application core and client UI

Icebreak's Cargo workspace is the root `icebreak` package, 43 crates under
`crates/`, and `testing/hosts`. The root package is the executable: the
command-line entry point and what the desktop gives the window that Rune doesn't
(links, starting at sign-in, keybinds, updates, the icons' artwork).
`testing/hosts` builds the stand-ins `scripts/ui-session` runs beside it, a tray
and a recorder of its test display. Every crate is named `icebreak-<name>`;
below, the name is shortened to what follows the prefix.

## The crates

The crates are in layers, bottom to top. A crate depends only on crates in its
own layer or below it, with the exceptions listed under the table. `cargo tree
-p icebreak-<name> -e normal --depth 1` lists what a crate uses, and
`scripts/crate-graph` prints the whole graph by depth.

| Layer | Crate | Holds |
|---|---|---|
| Data | [`text`](../crates/icebreak-text) | the text the app reads and writes: Discord's and Matrix's Markdown, links and mentions, the clock and the translated strings, with the build step that compiles the catalogues |
| | [`memory`](../crates/icebreak-memory) | when the machine is short of memory: what the system says of it, and telling those who can give some back; over `text` alone ([memory](memory.md)) |
| | [`plugin-api`](../crates/icebreak-plugin-api) | the wire types the app and the plugin helper both build: frames, manifest, capabilities, limits; no workspace crate below it |
| | [`media-hw`](../crates/icebreak-media-hw) | video on the GPU: what each GPU decodes and encodes, frames as GPU buffers between processes, screen capture through the portal and PipeWire, and the hardware codecs that make them; no C of its own and no service knowledge ([video on the GPU](client/video.md)) |
| | [`model`](../crates/icebreak-model) | what the window shows and the networks fill in: rooms, servers, members, messages, pictures, the people in a call, the ids that name a network's rooms, and the activities, feed entries and apps' commands every network's people can have. It builds `native/picture.c`, libyuv's scaling and conversion |
| | [`discord-proto`](../crates/icebreak-discord-proto) | what Discord says: payload types and their reading from JSON, the HTTP client's setup, the gateway's WebSocket, and the account's `Snapshot` |
| | [`plugin-types`](../crates/icebreak-plugin-types) | what the protocol and Discord's text service name of the plugin system (`MoreCall`, `Output`, `Note`, `News`, `envelope`), so neither names the plugin crates' modules; with `plugins` |
| | [`protocol`](../crates/icebreak-protocol) | what the window and the networks say to each other: `Command` and `Event` with their payloads (`chat/`), the `Desktop` trait the window asks the desktop through, the keybinds both read, and the background runtime |
| Services | [`plugins-spawn`](../crates/icebreak-plugins-spawn), [`plugins-store`](../crates/icebreak-plugins-store), [`plugins-ui`](../crates/icebreak-plugins-ui), [`plugins`](../crates/icebreak-plugins) | the plugin system's own half, in that order: finding the helper and building its sandbox; manifests, the registry, permissions, the network gate and the store; what the Plugins page and a plugin's widgets show; and `bridge/`, which owns the helper's pipes |
| | [`releases`](../crates/icebreak-releases) | which build this is, the releases GitHub lists, and whether one is newer: what the desktop's updater and a phone's update notice share ([newer releases](packaging.md#newer-releases)) |
| | [`opus`](../crates/icebreak-opus) | Opus in Rust (ropus) and a per-speaker jitter buffer, for Discord's calls and Matrix's on the Rust engine |
| | [`discord-voice-net`](../crates/icebreak-discord-voice-net) | voice's transport: RTP, congestion control, DAVE; it knows no account, and re-exports `opus` as its `opus` |
| | [`livekit`](../crates/icebreak-livekit) | LiveKit's client side on a pure-Rust WebRTC stack (str0m), with no libwebrtc: signalling, the publisher and subscriber connections, Opus audio, simulcast video and LiveKit's frame encryption ([Matrix calls on a pure-Rust WebRTC stack](matrix/rust-webrtc.md)) |
| | [`discord-api`](../crates/icebreak-discord-api) | the session: sign-in, the gateway, the HTTP API, the cache on disk, Rich Presence and the service that publishes the snapshot |
| | [`audio`](../crates/icebreak-audio) | everything with a thread of its own for sound and no network: the devices (`audio_io`), the sounds, a stream's sound and the microphone's processing (echo cancellation and gain control in `apm`, noise suppression, de-reverb, levelling, the voice gate and push to talk, which `microphone` runs in a call's order for Discord's calls and Matrix's on the Rust engine), and reading text aloud (`speech`, for Speak Message) |
| | [`media`](../crates/icebreak-media) | what turns bytes into pictures and video: the decoders, Go Live's encoders, the camera, the video player and the stream worker; `voice_devices`, which every network's calls share. It builds the C in `native/`, a slow build that rarely changes |
| | [`matrix`](../crates/icebreak-matrix) | Matrix: sign-in and the session store, encrypted rooms and their timelines, and MatrixRTC calls over LiveKit, on `livekit` by default (`matrix-rust-webrtc`) or on libwebrtc with `matrix-libwebrtc`, with the Matrix SDK that nothing else waits for |
| | [`discord-voice`](../crates/icebreak-discord-voice) | Discord's calls (`discord_voice`, `discord_audio`, `discord_video`), the soundboard, voice messages and their recorder |
| | [`discord-text`](../crates/icebreak-discord-text) | Discord's text chat: the service that answers the window's commands (`discord_text`), the rooms and servers it lists (`discord`), linking the account and the network settings |
| | [`themes`](../crates/icebreak-themes) | the window's colours as data, themes as packages and the template `icebreak theme new` writes |
| | [`discord`](../crates/icebreak-discord) | no library: the fake-server tests and the probes (`icebreak-discord-probe`) that run the Discord crates against Discord or its fake |
| | [`plugin-host`](../crates/icebreak-plugin-host) | the helper binary, built as `icebreak-plugins`: a process that runs plugins and nothing else |
| App | [`app-state`](../crates/icebreak-app-state) | the application's state: `Application`, `AppState`, `Action`, `Effect`, every area's state types and what reads them, the hook tables (`Driver`, `AdminTaps`, `PluginTaps`) and, with plugins, the session's plugin state |
| | [`app-conversation`](../crates/icebreak-app-conversation) | the conversation area's `XQueries` and `XActions` traits and their impls on `Application` |
| | [`app-admin`](../crates/icebreak-app-admin), [`app-account`](../crates/icebreak-app-account), [`app-expressions`](../crates/icebreak-app-expressions) | the same for server and channel settings and places (admin), profiles, joining, MFA and OAuth (account), and GIFs, stickers, polls and reactions (expressions); side by side, each over `app-conversation` |
| | [`app-plugins`](../crates/icebreak-app-plugins) | the application's side of the plugin system, over all the areas; with `plugins` |
| Core | [`core`](../crates/icebreak-core) | the assembler: `dispatch` and `apply`, the sync of the Discord snapshot, the backend and its runners, `install`, start-up code (`cli`, `logging`, `legacy`) and the tests that drive the whole |
| Window | [`rune-kit`](../crates/icebreak-rune-kit) | what the window's areas share: `Window` and the state each area keeps, the client and pump under it, the preferences and the look, the widgets every screen is built from |
| | [`rune-plugins-ui`](../crates/icebreak-rune-plugins-ui), [`-people`](../crates/icebreak-rune-people), [`-calls`](../crates/icebreak-rune-calls), [`-composer`](../crates/icebreak-rune-composer), [`-server-admin`](../crates/icebreak-rune-server-admin), [`-settings`](../crates/icebreak-rune-settings), [`-nav`](../crates/icebreak-rune-nav), [`-timeline`](../crates/icebreak-rune-timeline) | the screens, one crate for each group of areas, in the order each only names the ones before it; [how the client is built](client/structure.md#the-areas-order) lists what is in each |
| | [`rune`](../crates/icebreak-rune) | the assembler of the window, written in [Rune](https://github.com/anomalyco/rune): `view`, `setup` and `poll`, the desktop around it, and the Escape chain, sync and overlays of every area; see [the client](client/README.md) |
| Programs | root `icebreak`, [`mobile`](../crates/icebreak-mobile) | the executable; and that window on a phone, with Discord, Fluxer and Matrix and no desktop around it: the library Android loads (see [Android](building.md#android)) and the `icebreak-ios` program (see [iOS](building.md#ios)) |

The rules `scripts/crate-graph --check` enforces on every edge, `scripts/check`
runs it, and each says what to do instead:

- A data crate (`text`, `memory`, `model`, `plugin-api`, `plugin-types`,
  `protocol`, `discord-proto`) depends on no app, core or window crate. The only service
  crates one names are the ones its features need: `plugin-types` re-exports
  from the plugin crates that define its types. `text`, `model`, `protocol`
  and `discord-proto` name no service.
- A service crate (the Discord, plugin, audio, media, Matrix and themes crates
  and the helper) depends on no `icebreak-app-*`, `icebreak-core` or
  `icebreak-rune*` crate. Discord's text and voice crates build on the other
  Discord crates, the audio, media and protocol crates, and depend on no core;
  each network is a `Network` (`icebreak-protocol`'s `backend`) the program
  registers, and core's backend starts it.
- An `icebreak-app-*` crate depends on no core or window crate. An area that
  must call upward goes through the hook tables of `app-state`.
- The `icebreak-app-*` crates, `model` and `protocol` name no network: not its
  crate (`icebreak-discord*`, `icebreak-matrix`), even as a dev-dependency, nor
  its `discord` or `matrix` feature. What an area needs of a network it asks the
  account's `Directory`, the `Network` trait or the network taps of
  `app-state`, which core fills. Core, and the window crates that still take a
  Discord type or feature, are held to a baseline that only shrinks; see
  [guard rails](#guard-rails).
- Core depends on no window crate.
- A window crate depends on `icebreak-core` only where
  [the window's edges](client/structure.md#what-the-window-takes-from-core)
  list it: the kit, settings, server-admin and `rune`. The
  list is `WINDOW_CORE_EDGES` in the script, so a new edge to core fails; a
  type the window needs goes below core.
- Only the root and `mobile` depend on `icebreak-rune`.

An edit rebuilds the crate and every crate above it, so what changes often sits
high and what many crates use stays small. An edit to a screen rebuilds its
group crate, the groups over it and `rune`; one to `Command`, `Event` or a
state type rebuilds everything above it.

### Features

- `discord` is Discord through the account linked on the device: the root's
  brings `icebreak-discord-text`, which the program registers, and `desktop`
  turns it on, so the window shows Discord in every build. The audio, media and
  theme crates still name what only its calls use `discord`. Core, the area
  crates, `icebreak-app-state`, the model and protocol have no network feature,
  and none of them but core's tests and test fixtures names a network's crate
  (`scripts/crate-graph --check` fails on one): what a network says reaches
  them through its `Network`, the account's view, its `Directory` and the
  tables core fills.
- `matrix` adds Matrix alongside Discord, and `fluxer` adds Fluxer; both are
  default features. The program registers
  `icebreak-matrix` and the tests use `ICEBREAK_TEST_NETWORKS` to select
  the networks. Matrix calls use `icebreak-livekit` by default. The
  `matrix-libwebrtc` feature selects the older libwebrtc engine.
- `plugins` is the plugin system's state, the bridge to the helper and the
  window's plugin screens. The root defaults to it, and the crates above the
  plugin crates forward it.
- `test-fixtures` is what other crates' tests start from: sample states, and
  audio streams that open no device (`icebreak-audio`, `icebreak-core`, the
  `icebreak-app-*` crates, `icebreak-discord-voice`). A crate whose tests play
  or record audio turns on `icebreak-audio/test-fixtures` in its
  `[dev-dependencies]`, as `cfg(test)` doesn't reach a dependency. Core's
  includes a sample Discord server, so it brings Discord's crates.
- `testing` is on the window crates: the hooks and items `icebreak-rune`'s
  headless tests read. `icebreak-rune`'s dev-dependencies turn it on.
- `desktop` is the root's window and what the desktop gives it; `tooling` is
  Rune's headless flags (`--snap`, `--tree`, `--script`) in a release build.

LiveKit is a plain dependency of the audio, media, Matrix and Discord voice
crates, not a feature. [Building](building.md#networks) has the builds' feature
sets, and [building](building.md#building-and-testing-one-crate) how to build
and test one crate.

```mermaid
flowchart LR
    UI[Rune window] -->|Actions| App[Application model]
    App -->|State| UI
    App -->|Effects| Adapter[Client event loop]
    Adapter -->|Commands| Backend[Discord, Matrix and voice backends]
    Backend -->|Events| Adapter
    Adapter -->|Apply events| App
```

## Where things live

The window is `crates/icebreak-rune/src` on top of `crates/icebreak-rune-kit/src`
and a crate for each group of screens; `area/` in `icebreak-rune` is the order
the areas hook in, and `tests/` the window run headless. [How the client is
built](client/structure.md) lists what is in each. The menus a right click
opens are in `crates/icebreak-rune-people/src/menu/`, and the primitives screens
are built from are `crates/icebreak-rune-kit/src/widgets.rs`. The root crate's
`src/` holds `main.rs` and one module per part of the desktop that Rune doesn't
give, which `desktop.rs` hands the window as its desktop:
`icebreak_protocol::desktop::Desktop`.

The Discord connection is `crates/icebreak-discord-api/src/service/mod.rs`, with
its parts in `service/`: `tracker/` keeps the account's servers, voice, DMs,
friends and settings current from gateway events, `publisher.rs` sends out
snapshots of it, and `member_lists/` keeps the member lists beside channels. The
service publishes an `Arc<Snapshot>` (the type is in `icebreak-discord-proto`) on
a watch channel; `crates/icebreak-discord-text/src/discord_text.rs` receives it
and makes it the account's view, which it sends as `AccountEvent::View`.

An account's view (`AccountView`, `icebreak-protocol`'s `chat/view.rs`) is
what every network publishes of an account: its status, its own name and
picture, its rooms and servers, its friends, blocked and ignored people,
Favorites and the rest of what the window lists. The network builds it on
its own task, off the UI thread, and shares every list that didn't change
with the view before, so the app compares lists by address. Discord's
`discord/view.rs` builds one per snapshot: its `Index` (`discord/index.rs`)
turns a snapshot into rooms and servers, making again only those that
changed, and lists the channels hidden from the account as
`AccountCommand::ShowHiddenChannels` last said. Matrix sends one as it signs
in and as its room list changes. The rare questions about people and
places, such as a member's roles, whether someone is a bot, what a server's
roles let this account do or how it notifies it, go to the view's
`Directory` (`icebreak-model`'s `directory/`, a trait per area: `People`,
`Servers`, `Channels` for the channel list's layout, follows and
overwrites, `Threads` for threads and forums, `Apps` for where commands
are used, `Expressions` for the servers' emoji and stickers and whether
the account may use them). Discord's snapshot itself answers them
(`icebreak-discord-proto`'s `directory/`), so publishing it copies nothing,
and the app asks `AppState::directory_of(place)` without naming the
network. A list the app caches by the network's copy of it, such as a
server's stickers fetched ahead, is held as a `ListToken`, which is the same
while the network shares the same list. Pictures kept on disk are found
through `icebreak-model`'s `kept::kept_picture`, which the network that keeps
them (Discord's cache, as it opens) fills in. No app crate reads a
network's own types: what it needs of them is a `Directory` answer, a field
of the view, or a network tap (below).

`AppState::accounts` holds an `AccountState` for each network the build
signs in to (`icebreak-app-state`'s `state/accounts.rs`): the account's
last view, its connection, people and settings, and what its card shows.
The window reads them through accessors: `state.discord()`, the account a
room belongs to (`account_of`), and `primary()`, the account the window
signed in with first, Matrix's in a build with Matrix. `show_view` in
`crates/icebreak-core/src/application/account_view.rs` applies a new view:
`AppState::show_discord_view` (`icebreak-app-state`'s
`state/account_view.rs`) takes what it says of the account where it
changed, `show_lists` merges every account's rooms and servers, a call that
started ringing notifies, and `discord_account/view.rs` asks for what a
Discord view calls for after, such as unread marks and pictures fetched
ahead. `ids.rs` in `icebreak-model` reads and writes the room, server,
sender and folder ids of every network with a prefix (`split_room`,
`server_of`, `room_in(network, …)`, `split_folder`…), so the app names no
network's own format; Discord's (`room_id`, `parse_room`, `DM_GUILD`…) are
`icebreak-discord-proto`'s `ids.rs`, which `icebreak-discord-text`'s
`discord.rs` re-exports for the Discord crates, core and the window.

Media is in `crates/icebreak-media/src/`: `playback.rs` is the video playing in
the conversation view, which `video_player.rs` plays in the stream worker.
`stream_worker.rs` runs Go Live and video playback in a child process,
`icebreak --stream-worker`, so their memory goes when they stop, and on
Android and iOS, which start no such process, on a thread; it asks the
program for its TLS provider and log through `stream_worker::set_host`, which
`src/stream_worker.rs` supplies. `video.rs` reads video files, `sound_file.rs`
a sound file for the soundboard and a plugin's sounds, `encode.rs` encodes Go Live and the
camera, and `decode.rs` decodes a watched stream, each through C in `native/*.c`.
`voice_devices.rs` is what every network's calls share: the device lists, the
choices kept in `devices.toml` and sharing a window's sound. `audio_io.rs` and
`audio_io/` in `crates/icebreak-audio/src/` are Icebreak's own sound devices;
a plugin's sound installs media's decoder into `sounds::decoded::set_decoder`.

`vendor/` holds patched copies of webrtc-sys, matrix-rtc-livekit, davey and
tungstenite, plus x264's and FFmpeg's C source, which only builds off Linux
use; see [dependency sources](building.md#dependency-sources). LiveKit itself comes
from crates.io, not `vendor/`.

Plugins, behind the `plugins` feature, are the plugin system's own half in the
four plugin crates (`crates/icebreak-plugins*`) and the application's in
`crates/icebreak-app-state/src/plugins.rs` and `plugins/` and
`crates/icebreak-app-plugins/src/`, with `crates/icebreak-rune-plugins-ui/src/`
drawing them; see [plugins](plugins/README.md).

Two experiments stay in the tree: `experiment.rs` behind `--call-experiment`
and `voice_demo.rs` behind `--voice-demo`, both in `icebreak-matrix` and
dispatched from `src/main.rs`.

### Where new code goes

Put it in the lowest crate that can hold it, and in the layer its kind belongs
to; `scripts/crate-graph --check` refuses an edge the layers don't allow.

- **A type the window shows or a network fills in** goes in `icebreak-model`;
  **a command, event or payload** in `icebreak-protocol` (`chat/`, in the file
  of its area). Adding to either is a wide edit: everything above it rebuilds.
- **A field of the application's state, an `Action` or an `Effect`** goes in
  `icebreak-app-state` (`state/<area>.rs`, `action/`).
- **An area's behaviour** is a method of one of that area's extension traits in
  its `icebreak-app-*` crate (`XQueries` to read, `XActions` to act); a new area
  is a new crate beside the others only if it can't be a module of one.
  `dispatch` and `apply` route to it from `icebreak-core`
  (`application/dispatch/`).
- **A screen, a dialog or a panel** is a module of the group crate whose areas
  it belongs to: [adding a screen](client/structure.md#adding-a-screen). A
  new group of areas is a new `icebreak-rune-<group>` crate in the order
  [the client's doc](client/structure.md#the-areas-order) gives.
- **A Discord feature** goes through its layers, bottom to top: the payload in
  `icebreak-discord-proto`, the request in `icebreak-discord-api`, the
  command and event in `icebreak-protocol` and the text service in
  `icebreak-discord-text` (or the call in `icebreak-discord-voice`), the state
  and behaviour in `icebreak-app-*`, the screen in a window crate, and the
  fake in `testing/fake_discord/`;
  [Adding a Discord feature](discord/adding-a-feature.md) goes through it.
- **A Matrix feature** is in `icebreak-matrix`, behind `matrix`; it reaches the
  window through the same command, event and capability layers as Discord's.
- **A new network** is a crate that implements `Network`, and a `NetworkInfo`
  in `icebreak-model`; [Adding a network](networks/adding-a-network.md) lists
  every place that names one.
- **A new crate** goes under `crates/`, which the workspace's `members`
  globs; give it a kind in `scripts/crate-graph`, workspace dependencies where
  the root has them, and only the dependencies it uses (`cargo machete`).

## Shared application behavior

The application (`icebreak-app-state` and the `icebreak-app-*` area crates,
assembled in [`application/`](../crates/icebreak-core/src/application) of core)
owns navigation, remembered channels, per-room drafts, replies, the message being edited, delete confirmation,
selected timelines, account and trust status, history loading, call controls and
voice-switch confirmation. The backend saves drafts in the encrypted session
store and sends through the SDK's persistent send queue, which owns retries.
Its local preview uses the same model and emits no network effects.

A client sends an `Action` to `Application::dispatch` and applies backend events
with `Application::apply`. These methods return effects for starting a session
or sending a backend command. `AppState` supplies ordinary Rust data for rendering,
including shared timeline storage through `Arc<Vec<Arc<ChatMessage>>>`, whose
rows a backend sends again unchanged when they didn't change. Its rooms and
servers are `Arc`s shared with each network's own lists, which keep a room
or server while it stays the same.

The application's crates are in layers, each seeing only the layers under it:

| Layer | Where | Holds |
|---|---|---|
| State | `crates/icebreak-app-state/src/{state,action}/` | `Application`, `AppState` and its accessors, `Action`, `Effect`, every area's state types and constants, and the hook tables (`state/hooks.rs`) |
| Conversation | `crates/icebreak-app-conversation/src/` | the open conversation and what surrounds it: `compose` holds the composer, `aside` shows a Discord thread beside the open channel, `rooms`, `messages`, `members`, `calls`, `threads`, `forum`, `slash`, `session` |
| Admin, account, expressions | `crates/icebreak-app-{admin,account,expressions}/src/` | server and channel settings and `places`, which builds the menus of Discord servers, categories and channels (admin); profiles, joining, MFA and OAuth (account); GIFs, stickers, polls and reactions (expressions) |
| Plugins | `crates/icebreak-app-plugins/src/`, and `crates/icebreak-app-state/src/plugins/` for the session | the application's side of the plugin system |
| Assembler | `application/{dispatch,discord_account}` | `dispatch` and `apply`, which route each action and event to the area that handles it, and the sync of the Discord snapshot |

An area's behaviour is a pair of extension traits on `Application`
(`XQueries` for what the window reads, `XActions` for the rest); its types
are in `icebreak-app-state/src/state/<area>.rs`. Each layer's `prelude` holds the traits of the
layers under it and its own, so an area that calls one above it doesn't compile.
The few calls that must go up (`dispatch` and `apply` from inside an area, the
menus of the admin area, the plugins' taps) go through the function-pointer
tables of `state/hooks.rs` that `application::install()` fills. So does what an
area asks that no account answers (how an invite or a link of a network reads,
which networks the program signs in to, and with plugins, the networks'
message feeds and the Opus encoder and sound decoder):
`state/network_taps.rs` holds the table, and core's
`application/network_taps.rs` fills it from the networks the program
registered. A program makes its
`Application` with `application::new_application()`, which calls it; core's
`application.rs` lists the modules and holds the `prelude` a caller imports to
use the traits.

`application/dispatch/actions/mod.rs` and `dispatch/events/mod.rs` hold the `match` over every
action and event. It sends each variant to the file of its group (`overlays.rs`, `messages.rs`,
`session.rs` and so on), where its arm is. Four groups of actions are enums of their own in
`icebreak-app-state/src/action/` (`OverlayAction`, `PickerAction`, `PlaceAction`,
`SettingsAction`), which `Action` carries and one arm sends on whole.

A test that dispatches or applies needs the assembler, so it is in `icebreak-core`'s
`application/tests/` (the member menus, bots' forms, the plugin calls and the rest; an area
that outgrows one file becomes a folder: `mod.rs` holds its fixtures, and a file per topic holds its tests); an area
crate's own tests are the ones that touch no hook table.

The window ([`crates/icebreak-rune`](../crates/icebreak-rune)) owns input fields,
password masking, focus, filtering, scroll position, list virtualization,
device selectors, window state, theme and icons. It holds the application in
its `Client` (`client.rs`), and after each batch of the backend's events
`Window::poll` takes in only what changed (`lists.rs` works out the rail's and
the sidebar's lists, `pictures.rs` the pictures). A programmatic composer update uses the
new room's draft, so it cannot overwrite that draft with the previous room's
text.

Timeline rows retain text, attachment dimensions and message actions for all
loaded history. The timeline ends at the newest message, or is a window of
older messages that doesn't reach it (`AppState::detached`): `Action::Jump`
to a message that isn't loaded sends `RoomCommand::Around`, and the backend
shows the messages around it in place of the timeline, answering with
`RoomEvent::HistoryLoaded` before the window's `RoomEvent::Timeline`, so the
application can leave timelines meant for what showed before.
`RoomCommand::Earlier` and `RoomCommand::Later` add a page at either end, and each
`RoomEvent::HistoryLoaded` says whether the timeline reaches the room's first
message and its newest. `RoomCommand::Present` shows the newest again: Discord
keeps them beside the window, following live events, and Matrix rebuilds
its live timeline from the SDK's event cache. Neither loads them again. The UI reports visible item ids, with six rows of margin on
each side, through `OverlayAction::VisibleMessages` and `RoomCommand::VisibleMessages`.
Discord and Matrix download and decode previews for those items and release
distant decoded handles. A report goes out at once after a quiet spell and at most every 50 ms
while the view moves; reports reject old rooms,
and refresh when temporary message ids become server event ids even if the
row count stays the same. Discord's recent channels share an 8 MiB LRU cache
of decoded preview pixels; closing a channel clears its own preview handles
and the remembered application's handles. Active rows can hold additional
images outside the cache budget.

Virtualized server, DM, member, friend and message rows carry avatar URLs.
The window asks for a picture as a row that shows it is built
(`pictures.rs` in the client), and missing pictures are fetched in one batch.
`icebreak-media` decodes pictures into the renderer's own format (the window
installs the buffers' maker with `set_pixel_buffers`, from `icebreak-model`), so
the window draws a picture from the decoder's pixels rather than a copy. Animations are
decoded ahead on threads of their own, and let go of a second after the last
element drawing them ([how they play](client/rune.md#how-animated-pictures-play)).

## How a UI change flows through the code

A visible change usually touches each of these steps:

1. **View.** Each screen of the window is a module of
   `crates/icebreak-rune-<group>/src` (its group's crate) with a free function that draws it from the
   state (`AppState`, through `&Window`) with `widgets.rs`'s primitives (the kit's).
   Rune builds the view again after each change and keeps what didn't change,
   so a view only reads. Colours come from the theme (`Window::look`). [How the client is built](client/structure.md) has the
   rules, and [adding a screen](client/structure.md#adding-a-screen) the
   steps for a new one.
2. **Input.** An element's press, text or key runs its handler, a closure over
   `&mut Window` and Rune's `Tx`.
3. **Application.** The handler turns the input into an `Action` and
   dispatches it through `Window::dispatch`, which calls the `Client`'s
   `Application::dispatch` and executes the returned effects. `Action` is in
   `crates/icebreak-app-state/src/action/`; `dispatch` is in
   `crates/icebreak-core/src/application/dispatch/`, which routes each action to the
   area that handles it.
4. **Backend.** An `Effect::Backend(Command)` goes through `Backend::send` to
   the router in `crates/icebreak-core/src/chat/runner.rs`, which hands it to the
   session of the network its room id names, or to voice ([networks](#networks)). `icebreak-model`'s `voice.rs` holds what a
   call is made of and core's `voice/runner.rs` drives one; `audio_io/listing.rs`
   in `icebreak-audio` lists the audio devices. Matrix lives
   in `crates/icebreak-matrix` (`chat.rs`, `voice.rs`); Discord in
   `discord.rs`, `discord_text.rs` with its modules in `discord_text/`, and
   `network/` (the session, and its sign-in in `linking.rs`), in
   `crates/icebreak-discord-text/src/`, and `discord_voice.rs`
   with its modules in `discord_voice/`, `discord_audio.rs` and `discord_video.rs`,
   in `crates/icebreak-discord-voice/src/`. The Discord protocol itself is in
   `crates/icebreak-discord-api` (payloads in `crates/icebreak-discord-proto`,
   whose `src/event.rs` names the gateway's events; voice's transport in
   `crates/icebreak-discord-voice-net`). Backend events come back through `Application::apply`.
5. **State to window.** After a dispatch or a batch of events, `Window::poll`
   takes in what changed (the core counts changes to its rooms, servers and
   people lists, and shares messages by `Arc`), and the next view draws it.

Icebreak's own sound outside LiveKit's calls goes through
[`audio_io.rs`](../crates/icebreak-audio/src/audio_io.rs): Discord voice, the input
meter, ringing, Icebreak's sounds, a watched stream's or a video's sound, and what
other applications play for Go Live. It opens a microphone or speakers by the
device id `audio_io::listing` lists, `None` being the system's default, and reads or writes
on the caller's thread in the caller's own buffers. That's libpulse on Linux
(PulseAudio, or PipeWire's PulseAudio server), cpal on macOS, iOS and
Android, and WASAPI in shared mode on Windows, with
WebRTC's device ids naming its endpoints; see [Sound backends](voice.md#sound-backends).

Each `ChatRoom` carries its `network` and its `capabilities`, a set of
`Capability`, such as whether its messages can be forwarded or its
channels sit under categories, which its backend sets
([`network.rs`](../crates/icebreak-model/src/network.rs)). The application and
the UI ask a room for these rather than its network's name; code that
holds only an id reads its network with `Network::of`, and its parts with
`icebreak_model::ids` (`split_room`, `server_of`, `is_dm`…), which read the
ids of every network whose ids start with a prefix. Which networks this
build signs in to, the window asks `icebreak_app_state::networks()` and
`signs_in`, rather than its own Cargo features.

Each network's static facts are a `NetworkInfo` (`Network::info`): its
stable id, the name and icon shown, the prefix of its ids, its markup, and
the most its accounts, rooms, servers and calls can do, as `EnumSet`s of
[`capability.rs`](../crates/icebreak-model/src/capability.rs). A
`ChatServer` carries its own `ServerCapabilities`. What this account may
do is worked out by the backend as it lists a room, and kept on it as
`Permissions`, one bit per `chat::Permission`: `ChatRoom::allowed`,
`ChatServer::allowed`, and for each of a server's categories
`ChatServer::category_allowed`. Discord's come from its roles, overwrites
and a timeout ([Servers](discord/servers.md#permissions-and-roles)),
Matrix's from a room's power levels
([`power.rs`](../crates/icebreak-matrix/src/chat/power.rs)), read once per
room and again when an `m.room.power_levels` event changes them. A Discord
DM and a Matrix space hold none. `Application::may` answers from these
sets (`AppState::may`), where the room's or server's network does what the
permission needs (`Permission::needs`): Matrix's power levels let a
moderator kick, but Matrix has no roles to kick by, so it answers no there.

## Plugins

Plugins are behind the `plugins` Cargo feature, and their code sits on both
sides of a pipe. [`icebreak-plugin-api`](../crates/icebreak-plugin-api) is the
contract: the frames, the payloads a guest's exports and imports carry, the
manifest, the capabilities and the limits, with `serde` and no workspace
crate below it, because both processes build it. [`icebreak-plugin-host`](../crates/icebreak-plugin-host)
is the helper: `host.rs` is its main loop, `scheduler/` its mailboxes, lanes and
deadlines, `runtime/` the QuickJS (`rquickjs`) side, `pipe.rs` the frames on
stdin and stdout, `logging.rs` the rule that the helper's own lines go to stderr,
and `fetch/` the git install. The helper links `rquickjs` (QuickJS-NG) and `gix`
and runs only when needed.

The parent's half is the four plugin crates, the application's plugin state
and `icebreak-app-plugins`.
What the plugin system knows is in `crates/icebreak-plugins-store/`
(`registry.rs` holds what is enabled, `permissions.rs` checks each call against
the manifest and `grants.rs` keeps the hosts a person allowed, `network/` is
the gate a fetch goes through, `store/` reads the content-addressed store and
its lock file, `installing.rs` takes a plugin in, `safe_mode.rs` keeps what a
crash asks), `crates/icebreak-plugins-ui/` (`lib.rs` reads a manifest,
`marketplace.rs`, `settings.rs`, `page.rs`, `slots.rs` and `ui.rs` say what its
page and its widgets show) and `crates/icebreak-plugins-spawn/` (it finds the
helper's binary and builds its sandbox, with the Windows AppContainer code). The
ui crate builds on the store; neither names the other back.
`crates/icebreak-plugins/` holds `bridge/` and `view.rs`: it owns the helper's pipes as one Tokio task and
turns frames into events, because what crosses the pipe is a plugin's business.
The two things it can't give itself are the application's, and it asks for them
by trait: `bridge/tasks.rs` is the runtime its work runs on, `bridge/world.rs` the
application's state as the wire carries it, and `bridge/messages.rs` the answers it
hands back. `crates/icebreak-app-state/src/plugins/` is what only this application can
do: `state.rs` holds a session's plugins, `world.rs` publishes the application's
own state into the shape the wire carries and implements that trait, `audio.rs`
gives a plugin its sounds and recordings, `tasks.rs` the runtime behind
`bridge/tasks.rs`, and `identity.rs`, `presence.rs` and `retention.rs` the people
and messages it filters. The application's side is
`crates/icebreak-app-plugins/src/`: `lib.rs` turns the system on and
off, `calls/` does what a plugin asks the application to do, `compose/` holds
the send path's taps, `events/` what the system reports back, and `page.rs`
Settings → Plugins. The interface's is `crates/icebreak-rune-plugins-ui/src/`.

Nothing of it runs while no plugin is enabled: `AppState` carries no plugin
state, the helper process doesn't exist, and the taps in the send path, the event
path and the menus cost one check each.

A change to what a plugin can do usually touches each of these steps:

1. **Contract.** A new method, event kind or payload field goes in
   `icebreak-plugin-api`. Adding one keeps `API_VERSION`; changing what an
   existing one means raises it. See [the ABI](plugins/abi.md).
2. **Parent.** A host method is answered in `icebreak-plugins`' `bridge/`, which
   checks the capability in `icebreak-plugins-store`'s `permissions.rs` and, for a
   request, the host in its `network/` before doing any work.
3. **Helper.** What the guest's call becomes in the sandbox is
   `icebreak-plugin-host`'s `runtime/`, and when it runs is the scheduler's.
4. **Application.** An `Action` goes to `crates/icebreak-app-plugins/src/`, which decides
   what the effect is and hands it to the bridge; the answer comes back as an
   event, so a hook that looks synchronous is held in the application rather
   than in a thread.
5. **Interface.** Rows a plugin contributes are data the window draws with its
   own elements (`crates/icebreak-rune-plugins-ui/src/`): a plugin sends data and
   never an element, and the window decides how it looks. The
   consent dialog's lines are the manifest's capabilities, in the order
   `Capability::ALL` gives them, so the dialog and the plugin's page can't
   disagree.

The pages under [docs/plugins](plugins/README.md) describe the manifest, the ABI,
the permissions, the helper and how to write and test a plugin.

## Networks

A network is a `Network` (`crates/icebreak-protocol/src/backend.rs`), which
the program registers and the window and the router use without naming it.
What a network is, in the trait's methods:

- `info`: its `NetworkInfo`, below.
- `saved`: the accounts saved on this device, read from files alone, so
  Icebreak knows whether it can start without the sign-in screen
  (`SavedAccount`, one `active`).
- `sign_in`: how to add an account, a `SignInFlow` (`backend/sign_in.rs`): the
  intro and warning, and the `SignInStep`s offered together (a form of
  `SignInField`s, a QR code, a pasted token). The window draws it with
  its own widgets and sends back `SignInAnswers`, also for a code the
  sign-in then asks for (`SignInProgress::Challenge`).
- `settings` and `apply`: what the person can set for it, a `SettingSpec` each
  (`backend/settings.rs`: a toggle, text or a choice), which Settings →
  Networks draws and keeps as `networks.<id>.<key>`. `apply` takes a value as
  Icebreak starts and as it changes, and says why when it can't use it.
- `schemes` and `link`: the URL schemes the desktop hands it, and what one of
  its links names (`Linked`, with a `LinkTarget`: a room with an item, a
  server, an invite, a profile...), which the window opens.
- `start`: a `Session` for the saved account or the one signing in; below.
- `prepare` and `check_build`: readying what it keeps in the data folder before
  any session, and checking its native libraries link (`--smoke-test`, through core's `check_build`).
- What no session answers: `login_storage` (where a sign-in is kept, as
  Settings says), `picture_is_kept` (whether a picture needn't be fetched
  ahead), `invite_code`, `not_a_server` and `on_own_site` (how it writes its
  invites and which web pages are its own), and, with `plugins`,
  `watch_messages`, `emoji_reader` and `sticker_reader`. Each defaults to
  nothing.

Sign-in, settings and links are data and answers, not window code: no window
crate names a network to draw them. Discord's network is `DiscordNetwork` in
`icebreak-discord-text` (`network.rs`, with `network/` for its links,
settings, sign-in `linking.rs`, saved accounts and session); Matrix's is
`MatrixNetwork` in `icebreak-matrix` (`chat/network.rs`).
[Adding a network](networks/adding-a-network.md) lists what a new one takes.

### Registering and starting

The root and `icebreak-mobile` register the networks their features carry,
once, as they start: `networks()` in `src/main.rs` builds the list, and
`icebreak_core::chat::register` keeps it (`registered()` reads it back). The
order is the order they restore in: the window signs in with the first that has
an account saved active (`chat::can_restore` asks whether any has), and the
root lists Matrix first where it has it, then Discord. Core's tests and the
window's register none: with `test-fixtures`, core then asks Discord's
(`chat::asked`), and lists it, or the ids of `ICEBREAK_TEST_NETWORKS`
(`application/network_taps.rs`).

[`backend.rs`](../crates/icebreak-core/src/backend.rs) starts the router and
owns its command sender, background task and runtime reference. The client
retains this handle for the session, independently of the selected text or
voice channel. Events arrive through a Tokio receiver, so each UI framework
can choose how to wake its event loop; the window takes them in batches
through `pump.rs`, which wakes Rune's own loop. No timer polls the network or
redraws an idle window. The client keeps one backend across navigation and
drops its event receiver before releasing the backend.

The router (`chat/runner.rs`, `run`) starts the voice thread and then a
session for each registered network: `Network::start` returns a `Session`, a
queue of `Command`s and the task that carries them out. Each session is a task
of its own on the backend's runtime, so its wakes and its `select!` are
private; it sends its events to the window itself, through the
`SessionContext`'s `events` sender, and an account event says which network
sent it (`Event::Account(Network, AccountEvent)`). The window's account, the
one signing in or the one saved (`SessionContext::signs_in_window`), decides
whether a session that can't run ends the backend; another network's session
runs beside it, idle where no account is linked there.

### Commands and events

`Command` and `Event` (`crates/icebreak-protocol/src/chat/command.rs`,
`event.rs`) are enums of an enum for each area: `RoomCommand`, `PeopleCommand`,
`ServerCommand`, `ExpressionCommand`, `AppsCommand`, `MediaCommand`,
`AccountCommand` and `PluginCommand` (with `plugins`), and the same names ending
in `Event`, each in a file of its own under `command/` and `event/`. Voice's
are the model's `voice::Command` and `State`. `Command::route` says which
`Route` carries a command out: the voice thread, the network whose room or
account an id names (`Network::of`), every network (what changes which room is
open), or Discord for the areas only it has. The router (`route` in
`runner.rs`) hands the command to that network's session and drops it where the
build runs none. A network answers what it can: Discord's session passes each
command through the handlers of `discord_text/commands.rs`, Matrix's through
`Matrix::command` (`chat/command.rs`), and either says so in an event when a
room isn't its own. What the window may offer is not found by trying: it is
read from the capabilities below.

Signing out names a network (`AccountCommand::Logout(network)`), and only that
network's session signs out: the others run on. In the app
(`application/signing_out.rs`), its `LoggedOut` forgets that account, its rooms
and what was under way in them; where it was the window's account, the Discord
account linked beside it takes the window and its card. Only once no account is
left does the state reset to the sign-in screen. The backend ends once every
session has ended, signed out or failed; then the voice thread stops, and it
refuses further commands before its events end.
Discord's session beside another network's doesn't end as it signs out; it
waits for an account to be linked.

Plugins reach a network through the same enums. `PluginCommand` is what a
plugin asks of Discord on its own behalf: a command carried out for it
(`OnBehalf`), its presence, and questions Discord or Spotify answers; its
events are `PluginEvent`. A plugin lists the networks it works on in its
manifest (`networks`, [the manifest](plugins/manifest.md)) and sees only
those networks' rooms and events.

### What a network can do

A network's static facts are a `NetworkInfo` (`crates/icebreak-model/src/network.rs`; `Network::info`): its stable id, the name and icon shown, the
prefix of its ids, the `Markup` its messages are drawn and written in, and the
most its accounts, rooms, servers and calls can do, as `EnumSet`s of
[`capability.rs`](../crates/icebreak-model/src/capability.rs):
`AccountCapabilities`, `RoomCapabilities`, `ServerCapabilities` and
`CallCapabilities`. Each room (`ChatRoom::capabilities`) and server
(`ChatServer::capabilities`) carries the set its backend gave it, which may be
less than the network's most, and the application and the window ask those sets
rather than a network's name: a menu item, a button or a composer feature
appears when its capability does. What this account
may do besides is `Permissions`, which the backend works out as it lists a
room (the end of [How a UI change flows](#how-a-ui-change-flows-through-the-code)).

### Accounts

What a network publishes of an account is its `AccountView`
(`icebreak-protocol`'s `chat/view.rs`), sent as `AccountEvent::View`: status,
rooms and servers, friends and the rest of what the window lists, with the
unchanged lists shared with the view before. Its `Directory`
(`icebreak-model`'s `directory/`) answers the rare questions about people and
places from the network's own records, so the app asks
`AppState::directory_of(place)` without naming a network.
`AppState::accounts` holds an `AccountState` for each network the build signs
in to (`icebreak-app-state`'s `state/accounts.rs`, keyed by `AccountKey`):
its last view, its connection, people and settings, and what its card shows.
The tables core fills (`NetworkTaps`, `application/network_taps.rs`) give the
areas the answers that belong to no account, from the registered networks: the
sign-in flow, the settings and what `apply` does with one, invite codes, and
what a plugin's feed and pictures take. They also hold the plugin codecs, which
are no network's (`icebreak-app-plugins`' `codecs.rs`). "Where things live" has
the path of a view into the state.

### Calls

The voice thread (`voice/runner.rs`) knows no network. Each session offers its
account's calls in the `CallRegistry` as a `CallProvider`, through a `CallOffer`
(`icebreak-protocol`, `backend/calls.rs`); the thread joins a room's call
through the provider whose `owns` says the room is its. Discord's,
`DiscordCalls` in `icebreak-discord-voice`, runs a `CallSession` per call;
Matrix's, `MatrixCalls`, holds the session's lease on its client and store.
What a session asks of the thread about its own calls goes through its offer:
losing trust or signing out leaves only that network's call, Matrix refuses to
recover its keys only during a Matrix call, and withdrawing an offer waits
until the thread lets go of what the provider holds. Switching a call to
another network's room is a `Leave`, then a `Join`, which the window sends.

### Matrix's session

Matrix's session owns one Matrix client and its sync service, on a runtime of
its own with two worker threads, which shuts down as the session ends: once
sliding sync has run, the SDK's background tasks keep the client alive until
the runtime they run on goes, so a session on the shared runtime would keep the
client, its stores and its session lock after signing out. The calls it offers
lease that same client and encrypted store. Encryption and device trust checks
remain authoritative in the backend. Explicit logout stops voice and sync before
revoking the session; failed logout retains the account. Dropping the backend on
the client thread cancels its work without revoking saved credentials.

The core has no UI-framework dependency. Its native services still depend on
Tokio, fjall, OS credential storage and libwebrtc. A browser client will need
platform implementations for those services. This split shares app behavior
without claiming the native backend already runs on the web or Android.

### Guard rails

`scripts/crate-graph --check` keeps the networks below the code that uses
them. Beyond the layer rules, it counts what each app, leaf, core and window
crate names of a network, four ways: its dependencies on the network crates
(`icebreak-discord*`, `icebreak-matrix`), its source lines matching
`icebreak_(discord|matrix)`, its lines matching `feature = "discord"` or
`"matrix"`, and the Cargo features `discord` and `matrix` it names or turns on
in a dependency. A crate not listed in `NETWORK_BASELINE` in the script may
name none, so the `icebreak-app-*` crates, `model`, `protocol` and the window
crates the baseline doesn't list fail on the first. A listed crate (core, whose
tests and `test-fixtures` show Discord's snapshots, and the crates that take
Discord's types or the `discord` feature of media, audio or themes) may have at
most the counts listed, which only go down:
the check also fails when an entry is above the crate's count, so the commit
that removes a use lowers its entry in the same diff. `scripts/crate-graph
--check -v` prints each crate's count beside its entry. A network reaches the
rest through the `Network` trait, the account's view and its `Directory`, and
the tables core fills.

`scripts/check-network-cfgs` is the plain `grep -rnE` that the `scripts/check`
step `network-cfgs` and the lint job of CI both run: no `feature = "discord"` or
`"matrix"` in `core`, the `icebreak-app-*` crates, `model`, `protocol` or any
`icebreak-rune*` crate, with no baseline.

## The plugin helper

`icebreak-plugins` is a second executable, built from
[`crates/icebreak-plugin-host`](../crates/icebreak-plugin-host). Plugins run in it
rather than in Icebreak's process, so script VMs and guest memory are not
Icebreak's to carry; [plugins](plugins/README.md) has the lifecycle and the
reasoning behind the split.

Inside, the pipe owns the frames, the scheduler owns when and in what order a
plugin runs, and `runtime/` is QuickJS (`rquickjs`) behind both. A module's file is
checked for valid NUL-free UTF-8 and parsed without running
guest code at install time. The frames, envelopes and manifest are in
[`crates/icebreak-plugin-api`](../crates/icebreak-plugin-api), which both
processes build; [the ABI](plugins/abi.md) describes them.

The app and helper are both default workspace members. `cargo run` selects
the app, which asks Cargo to build the helper beside it during
[development](development.md#the-development-shell). Packaged builds ship both.

The plugin crates are the plugin system's own half — manifests, the store,
permissions and the network gate, the marketplace, what the Plugins page shows
and the bridge that starts the helper and answers a guest's calls. The
application's half is `crates/icebreak-app-state/src/plugins/` (the session's
plugin state and the application's own data in the shapes the wire carries) and
`icebreak-app-plugins`; neither runs while no plugin is enabled. The interface's
half is `crates/icebreak-rune-plugins-ui/src/`, behind the same feature; see
[plugins](plugins/README.md).

## Adding another native UI

1. Depend on `icebreak-core` for `new_application` and `Backend`, and on
   `icebreak-app-state` and the area crates' preludes to render and query
   `AppState`.
2. Dispatch user actions and execute returned effects. For a start effect, retain
   the `Backend` handle and receive its events. For a command effect, call `send`.
3. Feed rejected commands to `Application::backend_failed` and closed event streams
   to `Application::stopped`, then render the updated state.
4. Keep widget-specific work in the client. `selection_version` identifies a room
   change or re-selection; `reset_version` identifies a return to sign-in. Compare
   timeline `Arc` identities to detect timeline replacement without copying it.

Framework experiments can use the shared preview first and connect to the same
native backend afterward. They must preserve the model's behavior rather than
implement their own drafts, send handling or voice lifecycle.

## Checks and packaging

`scripts/check` checks the whole workspace, including the headless build
(`--no-default-features --features matrix,discord`), checks the plugin fixtures
and that each bundled `plugin.js` is what its TypeScript builds,
the crate graph (`scripts/crate-graph --check`; the rules are under
[the crates](#the-crates)) and the network cfgs (`scripts/check-network-cfgs`;
[guard rails](#guard-rails)), and builds and tests the plugin helper; see
[building](building.md#checks). Ignored chat
and voice tests belong to `icebreak-core`, so select them with
`cargo test -p icebreak-core`.

Library tests keep disposable fixtures under the workspace's
ignored `.local` directory even though Cargo runs them from the crate directory.
Windows runtime checks are in the [Windows guide](windows-beta.md).
