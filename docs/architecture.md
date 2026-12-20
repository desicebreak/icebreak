# Application core and client UI

Icebreak's Cargo workspace holds the executable and the crates that
build into its process, the three that make up the plugin system, one of which
is a binary of its own, and the stand-ins the test display runs beside the
window. The root `icebreak` package is the executable: the command-line entry
point and what the desktop gives the window that Rune doesn't (links, starting
at sign-in, keybinds, updates, the icons' artwork).
[`crates/icebreak-core`](../crates/icebreak-core) holds application behavior and the
native Matrix, Discord and voice backend: the assembler, with `dispatch`, `apply`, the
runners and `install`. It re-exports nothing; every other crate names the crate that
holds a type (`icebreak_model::chat::X`, `icebreak_app_state::Action`). The window
crates need core only for what core itself defines (see
[the window's edges](client/structure.md)).
[`crates/icebreak-text`](../crates/icebreak-text) is the text the app reads and writes, a
leaf below core: Discord's and Matrix's Markdown, links and mentions, the clock and
the translated strings, with the build step that compiles the catalogues.
[`crates/icebreak-model`](../crates/icebreak-model) is what the window shows and the
networks fill in: rooms, servers, members, messages, pictures, the people in a
call, and the ids that name a network's rooms. It sits above the text crate and
below the commands and events that carry it, and builds the one C file the
pictures need (`native/picture.c`, libyuv's scaling and conversion). With `discord` it
also holds the data types Discord's payloads become and the window names:
activities (`activity.rs`), the activity feed's entries, apps' commands
(`commands.rs`), permission bits and the `kept` traits for pictures Discord's
cache keeps. Reading them from Discord's JSON is `icebreak-discord-proto`'s, so the
model crate depends on no Discord crate: `cargo tree -p icebreak-model -e normal`
names none.
[`crates/icebreak-protocol`](../crates/icebreak-protocol) is what the window and the
networks say to each other: `Command` and `Event` with their payloads
(`chat/`: `command.rs` and `event.rs`, each with an enum per area in `command/` and `event/`, and the payloads by area), the `Desktop` trait the window asks the desktop through, the
keybinds both read and the background runtime. It changes with every
feature, which is why the model it carries is the crate below it.
[`crates/icebreak-plugin-types`](../crates/icebreak-plugin-types) is what the chat
protocol and the Discord text service name of the plugin system (`MoreCall`,
`Output`, `Note`, `News`, and the helpers that build an event), so neither
reaches into the plugin crates' modules; it re-exports the three that are
defined there and defines `News` itself.
[`crates/icebreak-audio`](../crates/icebreak-audio) is everything with a thread of
its own for sound and nothing that knows a network: the devices (`audio_io`) and what
plays through them, the sounds, a stream's sound, and the microphone's processing
(noise suppression, de-reverb, the declicker, levelling, push to talk). It sits above
the model crate. The soundboard, voice messages and the voice recorder are in
`icebreak-discord-voice`, because they need the decoders and the protocol's events and
name Discord; core installs the decoder for plugin sounds into
`sounds::decoded::set_decoder`.
[`crates/icebreak-media`](../crates/icebreak-media) is what turns bytes into pictures
and video: the decoders for pictures, stickers and video files, Go Live's encoders
and decoders, the camera, the video player and the stream worker that runs them in
a process of its own. It builds the C sources in `native/` against libwebrtc's
headers, x264 and FFmpeg, a slow build that rarely changes, so editing the core
doesn't repeat it. The stream worker asks the application above it for its TLS
provider and log through `stream_worker::set_host`; core's `stream_worker.rs`
supplies them.
`voice_devices` in the same crate is what every network's calls share: the device lists, the
choices kept in `devices.toml` and sharing a window's sound.
[`crates/icebreak-matrix`](../crates/icebreak-matrix) is Matrix: sign-in and the session store,
encrypted rooms and their timelines (`chat.rs`), and MatrixRTC calls over LiveKit
(`voice.rs`, `calls.rs`, `video.rs`), with the Matrix SDK, the MatrixRTC crates and
the LiveKit bindings they sit on, so no other crate waits for them. It sits above
the model, protocol, audio and media crates. The chat actor in core drives it
through `chat::Matrix` and gives it the voice worker as a `chat::VoiceControl`;
`live_fixtures.rs` makes the disposable accounts and rooms the live tests
need, here and in core.
[`crates/icebreak-app-state`](../crates/icebreak-app-state) is the application's state: `Application`, `AppState`,
`Action` and `Effect`, every area's state types and what reads them, the hook tables
(`Driver`, `AdminTaps`, `PluginTaps`) and, with plugins, the session's plugin state
(`plugins/`, which `PluginState` and the world a plugin reads need below the state). It
has a `prelude` of the type names every area uses, and `timestamps` (the clock's
12/24-hour choice and the timestamps in rendered text). Above it
[`icebreak-app-conversation`](../crates/icebreak-app-conversation)
holds the conversation area's `XQueries` and `XActions` traits and impls; above that,
side by side, [`icebreak-app-admin`](../crates/icebreak-app-admin),
[`icebreak-app-account`](../crates/icebreak-app-account) and
[`icebreak-app-expressions`](../crates/icebreak-app-expressions); above those,
only in a build with plugins, [`icebreak-app-plugins`](../crates/icebreak-app-plugins) is
the application's side of the plugin system. Each area crate has its own `prelude`
(its traits, with those of the areas below it). Core holds `dispatch` and `apply`, the
sync of the Discord snapshot, the runners and the tests that drive them, and the
traits of its own (`DiscordLinking`, `DiscordFriends`, `DiscordSnapshots`).
[`crates/icebreak-themes`](../crates/icebreak-themes) holds the themes: the window's
colours as data, themes as packages and the template `icebreak theme new`
writes. It builds on core, which does not name it; the window reaches it as
`icebreak_themes`.
[`crates/icebreak-discord`](../crates/icebreak-discord) has no library any more: it
keeps the fake-server tests and the probes (`icebreak-discord-probe`) of the three crates
that hold the Discord protocol. [`icebreak-discord-proto`](../crates/icebreak-discord-proto)
holds what Discord says (payload and data types, the HTTP client's setup, the
gateway's WebSocket) and the account's `Snapshot`, on top of `icebreak-model`;
[`icebreak-discord-voice-net`](../crates/icebreak-discord-voice-net) is voice's
transport (RTP, congestion control, DAVE, Opus), which knows no account;
[`icebreak-discord-api`](../crates/icebreak-discord-api) is the session: login,
the gateway, the HTTP API, the cache on disk, Rich Presence and the service.
(../crates/icebreak-discord-text) is Discord's text chat:
the service that answers the window's commands (`discord_text`), the rooms and servers
it lists (`discord`), linking the account (`discord_link`) and the network settings.
[`crates/icebreak-discord-voice`](../crates/icebreak-discord-voice) is Discord's calls
(`discord_voice`, `discord_audio`, `discord_video`), the soundboard, and voice messages and
their recorder. Both build on the Discord crates above and on the audio, media and
protocol crates, and depend on no core; text uses voice for its voice messages. The
backend runner and the voice runner in core start them directly. The audio and media
crates sit below the three Discord protocol crates.
[`crates/icebreak-rune`](../crates/icebreak-rune) is the window, written in
[Rune](https://github.com/anomalyco/rune); see [the client](client/README.md). It is the
assembler: the window's `view`, `setup` and `poll`, the desktop around it, and the Escape
chain, sync and overlays of every area, over the crates below.
[`crates/icebreak-rune-kit`](../crates/icebreak-rune-kit) is what the window's areas share:
`Window` and the state each area keeps, the client and pump under it, the
preferences and the look, and the widgets every screen is built from.
The screens are in eight crates over the kit, one for each group of areas, in the order
each only names the ones before it: [`icebreak-rune-plugins-ui`](../crates/icebreak-rune-plugins-ui),
[`-people`](../crates/icebreak-rune-people), [`-calls`](../crates/icebreak-rune-calls),
[`-composer`](../crates/icebreak-rune-composer), [`-server-admin`](../crates/icebreak-rune-server-admin),
[`-settings`](../crates/icebreak-rune-settings), [`-nav`](../crates/icebreak-rune-nav) and
[`-timeline`](../crates/icebreak-rune-timeline); [how the client is built](client/structure.md#the-areas-order)
lists what is in each.
[`crates/icebreak-mobile`](../crates/icebreak-mobile) is that window on a phone: the
entry point Android loads, with Discord and no desktop around it, and the
Kotlin activity that hands it the app's folder; see
[Android](building.md#android).
[`crates/icebreak-plugin-api`](../crates/icebreak-plugin-api) holds the wire types
Icebreak and the plugin helper both build. The plugin system's own knowledge —
manifests, the store and marketplace, permissions, the network gate and what the
Plugins page shows — is in three crates (`icebreak-plugins-store`,
`icebreak-plugins-spawn` and `icebreak-plugins-ui`), and
[`crates/icebreak-plugins`](../crates/icebreak-plugins) keeps the `bridge` to the
helper and the `view`.
[`crates/icebreak-plugin-host`](../crates/icebreak-plugin-host) is the last: it
builds `icebreak-plugins`, a process that runs plugins and nothing else, as
[plugins](plugins/README.md) describes.
[`testing/hosts`](../testing/hosts) builds the stand-ins `scripts/ui-session`
runs beside Icebreak: a tray and a recorder of its test display.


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

The window is `crates/icebreak-rune/src` on top of `crates/icebreak-rune-kit/src` and a crate for each group of
screens (`icebreak-rune-timeline`, `-nav`, `-calls`, `-settings` and so on, in an order each
only names the groups before it); `area/` in `icebreak-rune` is the order the areas hook in, and
`tests/` the window run headless; [how the client is built](client/structure.md)
lists them. The menus a right click opens are in `crates/icebreak-rune-people/src/menu/`. The primitives
screens are built from are `crates/icebreak-rune-kit/src/widgets.rs`. The root crate's `src/` holds
`main.rs` and one module per part of the desktop that Rune doesn't give,
which `desktop.rs` hands the window as its desktop:
`icebreak_protocol::desktop::Desktop`.

The Discord connection is `crates/icebreak-discord-api/src/service/mod.rs`, with its
parts in `service/`: `tracker/` keeps the account's servers, voice, DMs,
friends and settings current from gateway events, `publisher.rs` sends out
snapshots of it, and `member_lists.rs` keeps the member lists beside
channels. The service publishes an `Arc<Snapshot>` on a watch channel;
`crates/icebreak-discord-text/src/discord_text.rs` receives it and passes it on as
`AccountEvent::DiscordSnapshot`, which `show_snapshot` in `application/discord_account/snapshot.rs`
applies. `discord.rs` turns a snapshot into rooms and servers, making again
only those that changed. `ids.rs` holds the room, server and sender id helpers
(`room_id`, `parse_room`, `DM_GUILD`…) that the other modules share; `discord.rs`
re-exports them.

Media in `crates/icebreak-core/src/`: `playback.rs` is the video playing in
the conversation view, which `video_player.rs` plays in the stream worker.
`stream_worker.rs` runs Go Live and video playback in a child process,
`icebreak --stream-worker`, so their memory goes when they stop. `video.rs`
reads video files, `encode.rs` encodes Go Live and the camera, and
`decode.rs` decodes a watched stream, each through C in `native/*.c`.
`audio_io.rs` and `audio_io/` are Icebreak's own sound devices.

`vendor/` holds patched copies of webrtc-sys, matrix-rtc-livekit, davey and
tungstenite, plus x264's and FFmpeg's C source; see
[dependency sources](building.md#dependency-sources). LiveKit itself comes
from crates.io, not `vendor/`.

Plugins, behind the `plugins` feature, are the plugin system's own half in
`crates/icebreak-plugins/` (with the three crates under it) and the application's in
`crates/icebreak-app-state/src/plugins.rs` and `plugins/`, with `crates/icebreak-rune-plugins-ui/src/`
drawing them; see [plugins](plugins/README.md).

Two experiments stay in the tree: `experiment.rs` behind `--call-experiment`
and `voice_demo.rs` behind `--voice-demo`, both in icebreak-matrix and
dispatched from `src/main.rs`.

## Shared application behavior

[`application/`](../crates/icebreak-core/src/application) owns navigation,
remembered channels, per-room drafts, replies, the message being edited, delete confirmation,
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

The code is in layers, each seeing only the layers under it:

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
tables of `state/hooks.rs` that `application::install()` fills; a program makes its `Application` with `application::new_application()`, which calls it; `application.rs` lists the
modules and holds the `prelude` a caller imports to use the traits.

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
icebreak-core decodes pictures into the renderer's own format
(`set_pixel_buffers`), so the window draws a picture from the core's pixels
rather than a copy. A one-second timer releases animation decoders and their
last frames after they stop being used, and stops itself when no decoders
need checking.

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
   the chat actor in `crates/icebreak-core/src/chat/runner.rs`, which routes it to the
   network its room id names, or to voice. `voice/types.rs` holds what a call is
   made of and `voice/runner.rs` drives one; `audio_io/listing.rs` lists the
   audio devices. Matrix lives
   in `crates/icebreak-matrix` (`chat.rs`, `voice.rs`); Discord in
   `discord.rs`, `discord_text.rs` with its modules in `discord_text/` and
   `discord_link.rs`, in `crates/icebreak-discord-text/src/`, and `discord_voice.rs` with
   its modules in `discord_voice/`, `discord_audio.rs` and `discord_video.rs`, in `crates/icebreak-discord-voice/src/`. The Discord protocol itself is in
   `crates/icebreak-discord-api` (payloads in `crates/icebreak-discord-proto`, voice
   in `crates/icebreak-discord-voice-net`), and `src/event.rs` of the proto crate
   names the gateway's events. Backend events come back through `Application::apply`.
5. **State to window.** After a dispatch or a batch of events, `Window::poll`
   takes in what changed (the core counts changes to its rooms, servers and
   people lists, and shares messages by `Arc`), and the next view draws it.

Icebreak's own sound outside LiveKit's calls goes through
[`audio_io.rs`](../crates/icebreak-audio/src/audio_io.rs): Discord voice, the input
meter, ringing, Icebreak's sounds, a watched stream's or a video's sound, and what
other applications play for Go Live. It opens a microphone or speakers by the
device id LiveKit lists, `None` being the system's default, and reads or writes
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
manifest, the capabilities and the limits, with `serde` and no other dependency
because both processes build it. [`icebreak-plugin-host`](../crates/icebreak-plugin-host)
is the helper: `host.rs` is its main loop, `scheduler/` its mailboxes, lanes and
deadlines, `runtime/` the Luau (`mlua`) side, `pipe.rs` the frames on
stdin and stdout, `logging.rs` the rule that the helper's own lines go to stderr,
and `fetch/` the git install. The helper links `mlua` (Luau) and `gix`
and runs only when needed.

The parent's half is the plugin crates and the plugins part of `icebreak-core`.
What the plugin system knows is in `crates/icebreak-plugins-store/`
(`registry.rs` holds what is enabled, `permissions.rs` checks each call against
the manifest and `grants.rs` keeps the hosts a person allowed, `network.rs` is
the gate a fetch goes through, `store.rs` reads the content-addressed store and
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
off, `calls.rs` does what a plugin asks the application to do, `compose.rs` holds
the send path's taps, `events.rs` what the system reports back, and `page.rs`
Settings → Plugins. The interface's is `crates/icebreak-rune-plugins-ui/src/`.

Nothing of it runs while no plugin is enabled: `AppState` carries no plugin
state, the helper process doesn't exist, and the taps in the send path, the event
path and the menus cost one check each.

A change to what a plugin can do usually touches each of these steps:

1. **Contract.** A new method, event kind or payload field goes in
   `icebreak-plugin-api`. Adding one keeps `API_VERSION`; changing what an
   existing one means raises it. See [the ABI](plugins/abi.md).
2. **Parent.** A host method is answered in `icebreak-plugins`' `bridge/`, which
   checks the capability in `permissions.rs` beside it and, for a request, the
   host in `network.rs` before doing any work.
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

## Native backend ownership

[`backend.rs`](../crates/icebreak-core/src/backend.rs) starts the chat actor and owns
its command sender, background task and runtime reference. The client retains
this handle for the session, independently of the selected text or voice channel.
Incoming events arrive through a Tokio receiver, so each UI framework can choose
how to wake its event loop.

The window takes that receiver's events in batches, through `pump.rs`, which
wakes Rune's own loop. No timer polls the network or redraws an idle window. The client keeps
one backend across navigation and drops its event receiver before releasing
the backend.

The actor owns one Matrix session and its sync service. The voice controller
leases that same client and encrypted store. Encryption and device trust checks
remain authoritative in the backend. Explicit logout stops voice and sync before
revoking the session; failed logout retains the account. Dropping the backend on
the client thread cancels its work without revoking saved credentials.

The core has no UI-framework dependency. Its native services still
depend on Tokio, fjall, OS credential storage and libwebrtc. A browser client
will need platform implementations for those services. This split shares app
behavior without claiming the native backend already runs on the web or Android.

## The plugin helper

`icebreak-plugins` is a second executable, built from
[`crates/icebreak-plugin-host`](../crates/icebreak-plugin-host). Plugins run in it
rather than in Icebreak's process, so Luau VMs and guest memory are not
Icebreak's to carry; [plugins](plugins/README.md) has the lifecycle and the
reasoning behind the split.

Inside, the pipe owns the frames, the scheduler owns when and in what order a
plugin runs, and `runtime/` is Luau (`mlua`) behind both. A module's file is
checked for valid NUL-free UTF-8 and compiled to Luau bytecode without running
guest code at install time. The frames, envelopes and manifest are in
[`crates/icebreak-plugin-api`](../crates/icebreak-plugin-api), which both
processes build; [the ABI](plugins/abi.md) describes them.

The app and helper are both default workspace members. `cargo run` selects
the app, which asks Cargo to build the helper beside it during
[development](development.md#the-development-shell). Packaged builds ship both.

`crates/icebreak-plugins/` (with its store, spawn and ui crates) is the plugin system's own half — manifests, the store,
permissions and the network gate, the marketplace and what the Plugins page shows
— and `crates/icebreak-app-state/src/plugins/` is the application's: the bridge that
starts the helper and answers a guest's calls, the session's plugin state, and the
application's own data in the shapes the wire carries. Nothing in the second half
runs while no plugin is enabled. The interface's half is `crates/icebreak-rune-plugins-ui/src/`, behind the same
feature; see
[plugins](plugins/README.md).

## Adding another native UI

1. Depend on `icebreak-core` and render its `AppState`.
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
(`--no-default-features --features matrix,discord`), checks the plugin fixtures,
and builds and tests the plugin helper with Luau; see
[building](building.md#checks). Ignored chat
and voice tests belong to `icebreak-core`, so select them with
`cargo test -p icebreak-core`.

Library tests keep disposable fixtures under the workspace's
ignored `.local` directory even though Cargo runs them from the crate directory.
Windows runtime checks are in the [Windows guide](windows-beta.md).
