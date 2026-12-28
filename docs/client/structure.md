# How the client is built

## How it's built

The window is `crates/icebreak-rune`, a library on [Rune](https://github.com/anomalyco/rune)
that the root crate starts (`src/rune_window.rs`). It assembles the screens of eight
crates, one for each group of areas (`crates/icebreak-rune-timeline`, `-nav` and so on,
[below](#the-areas-order)), over `crates/icebreak-rune-kit`, which holds what the
areas share. They draw the application's state (`icebreak-app-state`, with the
`icebreak-app-*` area crates for queries), take from `icebreak-core` only
what [the table below](#what-the-window-takes-from-core) lists, and the root
crate gives them the desktop around it (see [architecture](../architecture.md)
and [the Rune window](rune.md)).

`lib.rs`'s `run` starts the core's client (the preview, a saved session or
the sign-in screen) and hands Rune an `AppSpec`: the view (`view::view`),
`Window::setup`, `Window::poll` and `Window::on_key`. `Window`
(`crates/icebreak-rune-kit/src/window.rs`) is the whole of the window's state: the `Client`
(`client.rs`, the loop between the core and the backend), `Prefs`
(`prefs.rs`, what `layout.toml` keeps), `Look` (`look.rs`, the theme's
colours and type sizes), the pump, the desktop's `Around` and a struct for
each area of its own (`ui/`).

- **View.** `view::view(&Window, &mut Cx<Window>)` builds the element tree
  from the state alone: the sign-in screen, or the rail, the sidebar and the
  conversation side by side, with the open dialogs and menus stacked over
  them (`view/mod.rs`). A view only reads. Rune keeps what didn't change
  between builds (keyed elements, `virtual_rows`), so each row, button and
  field carries a stable `.key(..)`, which the tests and the headless runs
  press by.
- **Input.** A handler (`on_press`, `on_key`, a field's change) is a closure
  over `&mut Window` and Rune's `Tx`. It either changes the window's own
  state or calls `Window::dispatch(Action)`, which runs the core and carries
  out the effects it returns.
- **Application.** `Application::dispatch` calls, through the hook
  table, core's `crates/icebreak-core/src/application/dispatch/`; see
  [architecture](../architecture.md#how-a-ui-change-flows-through-the-code).
- **Events.** The backend's events come through `pump.rs`: a task per stream
  on the core's runtime hands batches to a channel and wakes Rune, which
  calls `Window::poll`, where they are applied. Nothing polls on a timer.
  After a batch, `poll` takes in what changed: the core counts changes to
  its rooms and servers, and `lists.rs` works out the rail's and the
  sidebar's lists only then.

What costs is kept out of the view and the frame:

- Work that runs each event or frame touches only what changed. Settings are
  applied once per change (`Prefs::revision`, `apply.rs`); an idle window
  makes one comparison and asks Rune for nothing.
- Lists are `virtual_rows`: the sidebar, the timeline, the member list and
  the friends list build only the rows in view.
- Data held in two places is shared, not copied: rooms and servers by `Arc`
  with the core, pictures as the core's pixels wrapped once in an
  `Arc<[u8]>` (`pictures.rs`).
- Time-based changes wake Rune's own clock (`Tx::wake_at_key`), never a
  timer thread.

## Where code goes

`crates/icebreak-rune-kit/src` (the crate every area uses; it names no area's
view code, and an area reaches another through it):

- the window's state: `window.rs` (`Window`), `window_mobile.rs` (the compact
  layout's panes), `ui/` (what each area keeps between frames, one file per
  area; `ui/areas/` the structs that group them), `client.rs`, `pump.rs`,
  `prefs.rs`, `apply.rs`, `look.rs`, `lists.rs`, `pictures.rs`, `staging.rs`;
- the desktop around it: `notify.rs`, `clipboard.rs`, `dialogs.rs`, `links.rs`,
  `idle.rs`, `appearance.rs`, `see_through.rs`, `native.rs`, `voice_prefs.rs`,
  `custom_sounds.rs`, `permissions.rs`, `titlebar.rs`, `control_file.rs` (the
  command file the test display drives);
- what screens are built from: `widgets.rs` (buttons, rows, pills, modal
  cards), `icons.rs` (Icebreak's own SVG icons, one static each, and the
  icon buttons drawn with them), `form.rs`, `segments.rs`
  (a choice of a few as one card), `services.rs` (the icons of linked
  services), `markdown.rs`, `rich_text.rs`, `message_table.rs`,
  `code/` (code blocks: highlighting, labels, Mermaid and math), `link_tip.rs`,
  `places.rs` (the rows Forward To and Share to list), `uploads.rs`, `qr.rs`,
  `profile_kit.rs`, `profile_look.rs`, `rail.rs`,
  `sidebar_rows.rs`, `mobile/` (the phone's bar and pages);
- the shared screens: `times.rs`, `poll.rs`, `info_cards.rs`, `device_menu.rs`,
  `leave_ask.rs`, `sheet.rs`, `threads.rs`, `chrome/` (the modal card, the
  system notice, small dialogs, a server tag's card), `theme_art.rs`,
  `system_clock.rs`: what more than one area draws or needs, written over the
  kit's state alone;
- `hooks.rs`: what the kit asks of the areas above it, set by `icebreak-rune`
  in `app_spec`: Escape, opening Settings (`open_settings`,
  `open_settings_on`), playing a sound and the composer's Alt+Up. A low area
  calls the kit's `Window::open_settings_on`, never Settings' own function.

`crates/icebreak-rune/src`:

- the window: `lib.rs`, `window/` (`setup`, `poll`, `keys.rs` for the
  keyboard, `control.rs` for the test control file's commands), `view/mod.rs`
  (the page: what sits beside what) and `view/title_bar.rs`, `area/mod.rs` (the
  Escape chain, the sync and the overlays of all the areas, in one order) with
  `area/display.rs`, `area/chrome.rs` and `area/titlebar.rs`;
- the desktop around it: `desktop.rs` and `desktop/`, `tray.rs`, `instance.rs`,
  `shortcuts.rs`, `away.rs`, `keybinds_heard.rs`, `crash_dialog.rs`,
  `theme_run.rs`, `fold_off.rs` (the sidebar and members when plugins are off);
- the group crates, `crates/icebreak-rune-<group>/src` ([below](#the-areas-order)): the
  screens and what hooks them in, one crate for each group of areas. A crate holds
  the screens of its area (`signin.rs`,
  `channels.rs`, `call/`, `settings/` and so on; [the Rune window](rune.md#how-its-built)
  lists them), `area/` (one file for each area that keeps state of its own, each
  hooking itself in with free functions: `escape`, `sync` after the backend's
  events and `overlays` over the workspace; the state is in the kit's `ui/areas/`)
  and `chrome/` where the group has parts of the composer's and the timeline's
  chrome. `Window` is the kit's, so a screen's methods of `Window` are traits
  (`WindowTimes`, `WindowPeek`, ...) imported where they are called;
- `tests/`: the window run headless.

### The areas' order

The eight group crates form a DAG: a crate depends on the kit
(`icebreak-rune-kit`) and the groups before its own in this list, never one after
it, and none can name `icebreak-rune`'s `view`, `window`, `area` or `desktop`, which
are the top: Cargo enforces it. So a call upward goes through the kit's `hooks.rs`,
or through state: the caller sets what opens the screen. A group's modules are the
crate's own (`icebreak_rune_people::menu` from outside, `crate::menu` inside it), and a
`pub` item is one another group or `icebreak-rune` calls. Its test hooks and the items
`icebreak-rune`'s headless tests read are `cfg(any(test, feature = "testing"))`;
`icebreak-rune`'s dev-dependencies turn `testing` on. `plugins` and `matrix` are
forwarded from `icebreak-rune` down the whole chain, as the kit takes them.

| Group (crate `icebreak-rune-<group>`, with `_` as `-`) | What is in it | Names |
|---|---|---|
| `plugins_ui` (not `icebreak-plugins-ui`, the plugin system's own) | the plugin system's screens: slots, tree, toasts, tabs, the look and the `plugin_*` calls | kit |
| `people` | profiles, friends, the member list, requests, the status, the person's, place and activity menus (`menu/`) | `plugins_ui` |
| `calls` | the call (`call/`), the dock, video, playback and voice messages | `plugins_ui` |
| `server_admin` | server and channel settings, the server dialogs, boosts, onboarding | `people` |
| `settings` | Settings, signing in, accounts, MFA, and what Settings changes on the desktop: keybinds, autostart, updates, the `discord:` links | `plugins_ui`, `people`, `calls` |
| `composer` | the composer, the pickers, slash commands, the link dialogs, forwarding, new threads | `plugins_ui` |
| `nav` | the rail, the sidebar, the inbox, the switcher, Browse, Discover, peeking, the plugin column and folds | `plugins_ui`, `people`, `calls`, `server_admin`, `settings` |
| `timeline` | the conversation, its header, messages, reactions, forum, search and side panels | all of the above |

The root crate's `src/` holds `main.rs` and a module for each part of the
desktop that Rune doesn't give (`desktop.rs` hands them to the window as a
`icebreak_protocol::desktop::Desktop`).

### What the window takes from core

Every import names the crate that defines the type: `icebreak-model`,
`icebreak-protocol`, `icebreak-text`, `icebreak-app-state` and the `icebreak-app-*`
area crates (each has a `prelude` of its traits to import), and for Discord the
`icebreak-discord-*` crates. A window crate depends on `icebreak-core` only for what
core itself defines:

| Crate | What it takes from core |
|---|---|
| `kit` | `new_application` and `Backend` (`client.rs`), `layout_file` (`prefs.rs`), `zoom`, and the `DiscordLinking` trait |
| `settings` | `logging` and `legacy` |
| `server_admin`, `rune` | `chat::has_saved` and `chat::can_restore`, which ask the networks the program registered; `rune` also `default_directory` and `layout_file` |
| `calls`, `timeline`, `composer`, `people`, `nav`, `plugins_ui` | nothing |

`icebreak-mobile` and the root crate also take the start-up code (`init_tls`,
`default_directory`, `logging`, `cli`, and `chat::register` and `prepare` for
the networks they carry). The Matrix session commands are
`icebreak_matrix::cli`.

`scripts/crate-graph --check` holds the first column of the table: a window
crate not in it that gains a dependency on `icebreak-core` fails the check, and
the fix is to put the type it wants below core (in `icebreak-model`,
`icebreak-protocol`, `icebreak-app-state` or an area crate), or to add the crate
to `WINDOW_CORE_EDGES` in the script and a row here with the reason. Only the
root and `icebreak-mobile` depend on `icebreak-rune`.

Keep each file under 600 lines (`AGENTS.md`): an area grows into a folder of
modules, as the group crates have.

## Adding a screen

A dialog, menu or panel opened over the window takes these:

1. **State.** If the core opens it (a server's settings, a person's dialog,
   a poll's draft), the core holds it in `AppState` and the window keeps only
   the field being typed in. If the window opens it, its state is a struct
   in the area's `Ui` (`ui/*.rs` in the kit), or a field of `Window` when it is the
   window's alone. A `TextEdit` holds a field's text.
2. **View.** A free function of `&Window` and its state in its own file under
   its group's crate (`crates/icebreak-rune-<group>/src`, the one that names only the groups it needs: a call
   to a screen of a later group goes through the kit's `hooks.rs`, or the
   caller sets the state that opens it), built from the kit's `widgets.rs` (`modal_card` for a dialog that is a
   page on a phone) with the colours and sizes of `w.look`, never a literal.
   Every button, row and field has a stable `.key(..)`, such as `rail/discord:1400000000000000100`.
   Words go through `tr`, so the translations find them
   ([i18n](../i18n.md)).
3. **Hooks.** A dialog the core opens is added to the stack in
   `view::view`; one the window opens is pushed from its area's `overlays`.
   Escape closes it in the area's `escape`, at the `Layer` it belongs to
   (`Dialog` before the core's modals, `Overlay` before Settings closes,
   `Menu` before the composer's states). On a phone, a screen that is a page
   of its own is a pane or part of the kit's `mobile/` (see "Compact layout" in
   [the Rune window](rune.md#compact-layout)).
4. **Opening and acting.** A method of `Window` (an extension trait in the screen's file) opens it, and its handlers
   change its state or call `Window::dispatch`. Nothing a handler starts
   outlives the screen: a task is kept in the state and goes with it.
5. **A test** in `tests/` that opens it, presses and types by key as a person
   would and reads what reached the core or what the view shows (below).

## Tests

`cargo test --locked --profile fast -p icebreak-rune` runs the window headless
on the application's preview. The group crates and the kit have unit tests of
their own (`cargo test --locked --profile fast -p icebreak-rune-kit`); the
headless tests of every screen are `icebreak-rune`'s, which turns on each
crate's `testing` feature. Rune's `Runtime` lays it out and takes pointer and
key input as a person's, with no display. `tests/mod.rs` has the helpers
(`preview`, `signed_out`, `press` by key) and each area its file beside it.
A test names an element by its key, so a key that changes is a test that
changes with it. Tests of the desktop use a fake `Desktop` (`tests/desktop.rs`)
and no window.

For the whole program, `scripts/ui-session` runs Icebreak on a private Weston
display and drives it (see [building](../building.md)), and Rune's headless
flags (`--snap`, `--script`, `--tree`, through `ICEBREAK_RUNE_ARGS`) write
screenshots and the element tree ([the Rune window](rune.md#headless-for-screenshots-and-checks)).
