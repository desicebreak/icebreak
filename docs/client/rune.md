# The Rune window

The window is [`crates/icebreak-rune`](../../crates/icebreak-rune), built on
[Rune](https://github.com/anomalyco/rune), a GPU-rendered Rust UI framework
with its own layout, text, windowing and headless tooling. It drives
`icebreak-core` through `Action`s in, with `AppState` and the backend's events
coming out (see [architecture](../architecture.md)), so drafts, sending,
history and the network stay the core's and the window only draws them.

## Running it

The default build (the `desktop` feature) is the Rune window:

```sh
nix develop path:./nix --command cargo build --locked --profile fast
./target/fast/icebreak --preview
```

The window draws on the GPU (Rune's `CpuFirst::Gpu`), falling back to Rune's
CPU painter by itself when no GPU starts. Settings → Advanced → Render with
the GPU turns that off from the next start (`software_rendering` in
`layout.toml`), and `--renderer gpu|software` chooses for one start over the
setting. With software chosen, only the CPU painter draws (`CpuFirst::Only`).
`RUNE_CPU_FIRST` still overrides both, for debugging. `scripts/ui-session`
starts with `--renderer software` unless given `--renderer gpu`.
`--default-theme` and `--theme-dev FOLDER` work as they did (`theme_run.rs`,
`area/display.rs`): see [the display](window.md#display).

`src/main.rs` makes the `Shell` first, and `src/rune_window.rs` hands it to the
window (see `desktop.rs` below).

### Headless, for screenshots and checks

Rune renders a window headless with its real renderer and layout, on a
virtual clock, with no display. A build that isn't a debug one needs
`icebreak-rune`'s `tooling` feature for it, and Icebreak passes Rune its flags
from `ICEBREAK_RUNE_ARGS`, as Icebreak owns its command line:

```sh
cargo build --locked --profile fast --features icebreak-rune/tooling
ICEBREAK_RUNE_ARGS="--snap shot.png --settle --size 1120x760" \
  ./target/fast/icebreak --preview --data-dir .local/rune-preview
```

Against the fake Discord, so nothing reaches Discord, start
`bun testing/fake_discord.ts --port PORT` and set
`ICEBREAK_DISCORD_TEST_SERVER=http://127.0.0.1:PORT` (with
`ICEBREAK_DISCORD_TEST_UNLINKED=1` for the sign-in screen). The backend's
events come in real time, so add `--realtime --at 4` to snap once they
did. `--script steps.json` drives it: steps name elements by key, such as
`{"t": 2.5, "type": "tap", "key": "rail/discord:1400000000000000100"}` to open
the fake's server, `"composer"` for the composer, and
`{"type": "key", "name": "Enter"}` to send. `--tree tree.json` writes the
element tree with every key. Unset `WAYLAND_DISPLAY` and `DISPLAY` for such
runs: a failed start then can't open the crash dialog on the desktop.

`cargo test --locked --profile fast -p icebreak-rune` runs the window headless
on the core’s preview
(`crates/icebreak-rune/src/tests/`), pressing and typing as a person would.

## How it's built

Rune knows an element by its keys and its place in the tree, and forgets what it kept for
one that moves, such as where a list was scrolled. The workspace therefore sits at one
place whatever is around it: the layer for menus and dialogs is there with nothing open
(`view/mod.rs`), the title bar's place is held when no bar is drawn (`view/title_bar.rs`),
and a phone's place for the call bar is held with no call (`mobile::frame`). Something new
over or beside the conversation is added next to it, never around it.

Controls are drawn with Icebreak's own SVG icons (`crates/icebreak-rune-kit/src/icons.rs`: one
static `rune::Icon` for each file in `assets/icons/ui`, named as the iced window named
them, with `draw`, `icon_button`, `ghost_button`, `checkbox` and `radio`), never with a Unicode
glyph or an emoji standing in for one. A button says what it does as its screen-reader
label and its tip. Rune keys an icon's raster by the static's address, so each is parsed
and rasterised once per size and tinted as it is painted; use the statics, not `const`s
or copies. What stays text: real emoji (the picker, reactions, messages), typographic
characters (bullets, the ellipsis, ∞, −, ‹ › in a text), the plugin widget tree's text cells and collapse markers (a
plugin's own words), a "☑ I have read the rules" button's mark, and the placeholder
emoji of a role or a soundboard sound.

The files named without a folder below (`client.rs`, `pump.rs`, `prefs.rs`, `look.rs`,
`apply.rs`, `widgets.rs`, `markdown.rs` and the other shared ones) are in
`crates/icebreak-rune-kit/src`; [how the client is built](structure.md#where-code-goes) lists both crates.

- `lib.rs` starts the core's client (the preview, a saved session, or
  nothing for the sign-in screen) and runs Rune's `App` on it.
- `client.rs` is the loop between the core and the backend: `dispatch` and
  `apply` run the core and carry out its effects: sounds, notifications
  and copied pictures go to the desktop, plugin effects to the plugin host.
- `apply.rs` applies Settings' choices to Rune and the desktop when they
  change (see "Settings the window applies").
- `pump.rs` carries the backend's events and linking's progress to the
  window's thread: a task per stream receives on the core's Tokio runtime,
  hands batches to a channel and wakes Rune. Rune calls the window's `poll`,
  which applies them. Nothing polls on a timer, so an idle window does no
  work. A new backend's stream replaces the last one's, whose late events
  are dropped.
- `dialogs.rs` shows the system's file dialogs through Rune's `Tx`
  (`pick_file`, `pick_files`, `pick_save_file`: the XDG FileChooser portal on
  Linux, IFileDialog on Windows, NSOpenPanel on macOS, the
  document pickers on Android and iOS). A view calls `Window::ask(Ask::…)`, which only queues;
  `poll` holds the `Tx`, so it shows the next dialog, one at a time (a
  later person's ask replaces one still waiting). A dialog gives handles
  (`FileHandle`), which the platforms with no paths need: a handle with a
  path is used where it is, one without (an Android `content://` document)
  is streamed once into `staging.rs`'s folder, off the window's thread, and
  goes on by that path, as the core stages and sends files by path. Saving
  an attachment needs a path (the backend writes to one), so a save place
  with none is logged and left for the mobile port.
- `clipboard.rs` is Ctrl+V and Copy through Rune's clipboard
  (`Tx::clipboard_formats`, `read_clipboard`, `read_clipboard_format`,
  `copy_rich`; on Wayland Rune takes data-control and, on GNOME, the
  window's data device). A paste that isn't text alone stages copied files,
  else a picture as the bytes it was copied as (PNG, GIF, WebP, JPEG in
  that order, so a GIF stays animated), else the PNG Rune makes of a bitmap
  (`CF_DIB`); the picture is saved as `image.<extension>` in the staging
  folder. Copy picture puts the picture's first frame, as PNG, on the
  clipboard. File drops are Rune's per-element `on_drop_files` and
  `on_drop_hover`, whose Wayland data device is Rune's own.
- `desktop.rs` is the desktop around the window: the root crate's
  `desktop::Shell` through
  `icebreak_core::desktop::Desktop`, for what Rune doesn't give (updates, the
  artwork, keybinds). It starts the tray and notifications
  once Rune gives the waker; what they hear (the tray's menu, a
  notification's click, a later start of Icebreak handing over) comes
  through the pump. Opening, bringing forward and quitting happen on the
  hearing thread through Rune's `AppHandle`, so they work while the window
  is closed into the tray. After each change it shows the core's
  notifications while the window isn't focused, plays its sounds (Settings →
  Sounds' set and volumes, from `layout.toml`), copies its pictures (`clipboard.rs`), and
  tells the tray's dot and the Linux launcher's count only when they
  change. Closing the window closes it into the tray where one shows the
  icon and Close to tray is on (Rune keeps running, `App::keep_running`);
  otherwise Icebreak quits.
- `tray.rs` and `notify.rs` are the tray and notifications on Rune, on every
  platform with the same code. The tray is `rune::Tray` (a StatusNotifierItem
  with its dbusmenu on Linux, `Shell_NotifyIcon` on its own thread on
  Windows, an `NSStatusItem` on macOS): its menu is Open Icebreak, Disconnect
  (only in a call, by `set_menu`), Check for updates, Restart Icebreak and
  Quit; the unread dot is a second set of frames, drawn by the root crate's
  resvg code (`Desktop::tray_icons`) and swapped by `set_icon` when the dot
  comes or goes. `TrayEvent::HostChanged` becomes `TrayChoice::Available`, so
  closing into the tray follows whether a host shows the icon (until the bus
  says, the tray counts as shown). A click's xdg-activation token
  (the tray's `Activate`, a notification's `Click::activation_token`) goes to
  `AppHandle::activate`. Notifications are `rune-notify`: `notify::identity`
  gives the process its name, icon and desktop entry before the window opens
  (on Windows the AppUserModelID, with the icon written to
  `notifications/icon.png` in the data folder); each notification is silent,
  carries its conversation, and a click opens it, or a plugin's button on it
  hands over `room\u{1f}button`. The core's `Desktop::tray` and
  `Desktop::notifier` (and the `Tray` and `Notifier` traits) remain only as the
  seam the tests' fake desktop uses, with no window; the root crate's `Shell`
  doesn't implement them. On Windows `notify::identity` adds
  `Identity::activation("icebreak")`, so a toast left in the notification
  centre after Icebreak quit starts it: the click is a
  `icebreak://notification/<id>?room=…` link, which `rune_notify::register`
  points at this program (it replaces the installer's `--open-link "%1"`
  command with `"%1"`, which `main` reads the same). The link takes the
  first start's `Options::open_link`, or `on_open_url` in a running one
  (`links::link_to_open`), and waits for Discord like a Discord link
  (`Window::open_pending_link`), then opens what a click does
  (`notify::room_of_link`). Limits: Linux's servers hand a click only to the
  process that posted it, so a click after quitting can't carry the room; and
  a menu pick has no activation token, so Open from the menu can't focus a
  Wayland window, though clicking the icon can (Rune's `TrayEvent::Menu`
  carries none, and a window closed into the tray has no surface to ask for
  one with).
- `crates/icebreak-rune-settings/src/updates.rs` looks for releases at start and
  every six hours with Check for updates on (a wake on Rune's clock, not a
  timer thread), on Check now and the tray's Check for updates, and tells
  of a newer one once in a notification that opens About. Once an update
  is ready, the window ends with `Exit::Update`, and the tray's Restart with
  `Exit::Restart`; `src/rune_window.rs` then finishes the update or starts
  Icebreak again.
- `links.rs` opens Discord's own links in Icebreak: one clicked in a
  message, and one a later start handed over, once Discord is online.
- `keybinds/` is push to talk and the Keybinds page: the root crate's
  watcher watches what `layout.toml` has (`voice_prefs.rs` reads it, and
  applies the voice settings to the core as the window starts), told again
  only when that changes. `heard.rs` hears the window's own keys by Rune's
  window-wide hooks (`App::on_key_capture`, `on_key_up_capture`, and
  `on_key` for a modifier alone), before whatever has the focus, so a key
  typed in the composer runs keybinds too; each goes to the desktop by scan
  code and on to the window. `record.rs` records a keybind's keys in
  Settings: while it does, every key is its alone and the watcher rests;
  Escape alone stops it, and the keys are kept once all are up.
- `window.rs` is the window's state: the client, the composer's and the
  token field's `TextEdit`s, the QR code's picture and the lists. `poll`
  takes in events, then keeps the composer and the core's draft in step:
  typing sends `Action::SetDraft`; a new room (`selection_version`) or a
  draft the core changed itself (a sent message's, once the network took
  it) replaces the composer's text.
- `lists.rs` works out what the rail and the sidebar list only when the
  core's rooms or servers change (`list_changes`) or another place opens,
  sharing the core's rooms by `Arc`.
- `pictures.rs` installs the core’s pixel buffer before starting the backend.
  Each decoded vector moves into an `Arc<[u8]>` with one conversion copy.
  The first row to draw it creates a Rune handle sharing those bytes.
  Rune’s visible row ranges drive DM and author avatar requests, attachment
  decoding and history paging. Visibility alone does not mark a room read.
- `look.rs` reads a theme's colours (`icebreak_themes::theme`) into Rune's: a built-in theme, one of the
  person's own (`custom_themes`), or an installed package resolved to its
  colours. Rune draws a package's colours alone; its art, fonts, sounds
  and motion aren't drawn yet.
- `theme_cli.rs` is the `icebreak theme` command line
  (`icebreak_rune::theme_cli::run`); it reads custom themes from `layout.toml`
  directly.
- `view/` is split into focused modules (each kept under the 600-line cap):
  `signin.rs`, `rail.rs`, `channels.rs`, `conversation.rs`, `timeline.rs`,
  `actions.rs`, `attachment.rs`, `embed.rs`, `markdown.rs`, `poll.rs`,
  `viewer.rs`, `forward.rs`, `panels.rs`, `members.rs`, `profile.rs`,
  `friends.rs`, `requests.rs`, `account.rs`, `switcher.rs`,
  `voice.rs`, `threads.rs`, `new_thread.rs`, `leave_ask.rs`, `aside.rs`,
  `composer_tools.rs`, `new_dm.rs`, `servers.rs`, `discover.rs`,
  `onboarding.rs`, `interactions.rs`, `interaction_modals.rs`, `inbox.rs`,
  `mfa.rs`, `person_dialog.rs` and the shared primitives in `kit.rs`. Right-click menus are described in [menus](menus.md).
  `chrome/` holds the pieces around the timeline that `area/chrome.rs` hooks
  in: the composer (its hint strip, request bar, icon buttons with tips
  (+ and its menu, the eye, mic, GIF, sticker and emoji) and
  formatting preview), the Unreads tab and its Mark All as Read question
  and notification settings, the thread list, Select Friends, system
  notices, Active Now beside the friends list (over it in tall ones), the
  server tag chip and its card, the `:emoji` suggestions over the composer
  (`emoji_suggest.rs`), search's count, Indexing, bots question and
  Filters button, and the delete, pins and embeds protips and questions. The
  field menu's words (Cut, Copy, Paste, Select All) are set once from
  `tr` by that area.
  The Friends heading opens Pending and Blocked on desktop. Compact layouts
  keep both actions in the header. Friends rows show avatar decorations
  under the presence indicator, styled
  names and server tags according to Appearance. The list requests artwork
  for visible rows. Active Now separates each card’s header from its details
  and leaves the full list width available at 1200 px and below.
  `friends_extra.rs` also draws Add Friend's dialog off the friends list.
  `link_dialogs.rs` is the scheduled event, gift and OAuth dialogs (the OAuth one
  picks the server to add to; `LinkUi` keeps its dropdown and the copied address).
  `search_filters/` is the popout under the header's search box (its
  Filters, History, people, channels and answers, a date filter's
  calendar; `crates/icebreak-rune-timeline/src/area/search.rs` hooks it) and Discord's Filters dialog
  (From, In, Has, Mentions, up to four dates, Author Type, Pinned; Apply
  Filters writes them back into the box, a filter past 512 characters asks
  to go back). The popout's History is kept for the session only.
  `settings/` is User Settings: the frame, the search field and the nav
  by group in `mod.rs`; the settings table in `catalog/`
  (each setting's name, what it does, the rest behind its info button,
  its card and where a search finds it), the search's results in
  `search.rs`, each card's Reset in `restore.rs`, the rows, switches,
  steppers and choices pages are made of in `form.rs`, the file dialogs
  pages open in `picking.rs` (asked through `dialogs.rs` as `Ask::Settings`;
  what opens comes back as `Inbound::SettingsFiles`), and a module per group of pages
  (`keybinds.rs` the Keybinds page and the keys row Voice shares,
  `voice/` Voice & Video with its mic test, sensitivity meter and camera
  test, `sounds/` Sounds with the soundboard and Streamer Mode,
  `theme/` Appearance, Themes (installed packages with Apply, a 30-second
  try with Keep and Revert, and Turn off theme; the applied package's options under Appearance's Theme options, kept as `theme_options`), the colour editor whose
  colours show as they're typed, and Window's icon, title bar and
  see-through cards, which keep their choices (what the window applies of them is under
  "Settings the window applies"),
  `about.rs` About and the notice of a release under the sections). Rune
  has no sliders or dropdowns, so volumes and levels are steppers and a
  setting's few options sit side by side. Window's and Advanced's
  switches for starting at sign-in and Discord's links ask the desktop as
  Settings opens, not each frame. `server_settings/` is a folder of its own: the frame, nav and bar in
  `mod.rs`, the controls its pages share in `form.rs`, and a module per
  group of pages. The sidebar, timeline,
  member list and friends list use `virtual_rows`, which build only the
  rows in view; the timeline follows the newest message while it's
  scrolled to the end.

Keep each file under 600 lines (`AGENTS.md`): an area grows into a folder
of modules, as `view/` is, rather than one long file.

## The desktop on Rune

The window takes each concern from Rune (`rune-shell`, `rune-notify`) where it
covers it, and the rest from the root crate's `src/` modules through
`desktop::Shell`. What each concern uses:

| Concern | Where it lives | Notes |
|---|---|---|
| Light or dark, reduced motion | `appearance.rs`: `ColorScheme::System`, and what the view reads (`Cx::system_dark`, `Cx::system_reduced_motion`) from Rune's portal watch (GSettings, GTK and `kdeglobals` where there is no portal), the system's own on Windows and macOS, the platform's on iOS and Android | |
| Starting at sign-in | `crates/icebreak-rune-settings/src/autostart.rs`: `rune::login_item` writes the entry (Linux `<app id>.desktop`; Windows the `Run` value `Icebreak`); `refresh_autostart` rewrites an entry that is on with this start's path; on Windows enabling also clears Task Manager's `StartupApproved` off (`windows-registry`, which Rune doesn't) | Rune says an entry is there, not its arguments, so the tray mode is kept in `layout.toml` (`autostart_tray`); an entry with none yet is read once from the entry itself (`crates/icebreak-rune-settings/src/autostart/legacy.rs`: the `Exec` line through `freedesktop-desktop-entry`, or the `Run` value). Flatpak's Background portal has no status query, so there the page is hidden |
| Launcher and taskbar badge | `rune::taskbar::set_app_badge` | |
| Crash dialog | `crash_dialog.rs`: `rune::MessageDialog` (AppKit's alert, Windows' task dialog, `zenity` or `kdialog` on Linux). `src/crash.rs` saves the report, then calls `icebreak_rune::show_crash_dialog` in the failing process, once the window ended, with no child process | Where the system has no dialog (Linux without either helper, no display, a headless run) only the report and the log are left. Rune opens a link only from a window, so the dialog names the bug report's page and offers the report's folder. `App::on_panic` recovers a panic in a window's view in the canvas, not a failed process, so it isn't this |
| Blur behind a see-through window | `see_through.rs`: `Tx::set_window_transparent` and `WindowBackdrop` (Wayland `ext-background-effect-v1` with KDE's blur as the older one; Windows 11 Acrylic, Mica, Mica Alt), asked from Appearance's `see_through` in `layout.toml`, and at start in `WindowOptions` so the window isn't made again | On X11 `native.rs` sets KWin's `_KDE_NET_WM_BLUR_BEHIND_REGION` through `x11rb` (the window id from `WindowHandle::with_raw_handle`, handed over by `App::on_window`), where the window manager lists it. The grounds' alpha and the frost are drawn by the themes area, which reads `Prefs::see_through` |
| Window icon | `rune::set_app_icon` with the PNG the root crate's `src/icon.rs` draws from the SVG, a theme's colours or a picture (`Desktop::window_icon_png`) | Rune carries an icon only on windows opened after the call, so a changed Appearance icon shows from the next window. `src/icon.rs` also draws the tray's frames and the notification's PNG |
| Restart | `Exit::Restart` and `Exit::Update` end the window; `src/rune_window.rs` then calls `src/relaunch.rs` | The restart starts after the window has released the data folder. It drops `--open-link`, `--renderer` and `--background` (it follows the setting and shows the window), keeps `--default-theme` and `--theme-dev`, and adds `--no-plugins` in safe mode |
| Window placement | `placement.rs`, `area/display.rs` | `App::on_placement` hears where the window is (Windows, macOS, X11), kept in `layout.toml` under `placement` a moment after it stops changing; `App::window_placement` puts it back, and Rune itself drops a position no connected display shows and keeps the size. Wayland tells no place, so only the size is kept there (from the view's size and scale) |
| Idle time | `away.rs`: `rune::power::system_idle_time` first; on Linux, where Rune has none, `idle.rs` asks `Desktop::system_idle` on the blocking pool and the window looks again a quarter second later; the reading is the root crate's `src/idle.rs` | Rune's Linux reading is GNOME's Mutter and `org.freedesktop.ScreenSaver` only. sway, Hyprland, COSMIC and X11 get none from it, so the compositor's `ext-idle-notify-v1` and the X11 screensaver extension are Icebreak's (a candidate to give to Rune) |

## How animated pictures play

`crates/icebreak-rune-kit/src/pictures/player.rs` gives each GIF, WebP, APNG,
video or Lottie that moves one Rune handle, which every element drawing it
holds. `pictures::tick`, run at each of the window's polls, puts the frame that's due into
the handle: Rune draws that without the window's view being built again. The
next frame is due a delay after the last one *was*, not after it was drawn, so
a picture keeps its file's pace. Once a second passes with nothing drawing it, its
player goes; in a hidden window none advances.

Frames are decoded on threads of their own (`pictures/reel.rs`), for two
thirds of the processor's, sixteen at most, which end when idle: 120 ms of
frames ahead of each that plays, three to eight, the picture that
runs out first going first. One that isn't decoded in time holds up that
picture alone, and wakes the window once it's there. Before any of that go
the first frames of what's in view with none; once a list has scrolled past
a picture, no more of it is decoded.

A picker's list says which of its pictures are in view or near
(`pictures::play`, `image_in_list`); elsewhere a picture plays while an
element draws it. A decoder that can't leave its thread stays on one:
Lottie's renderer does (`icebreak-media`'s `decoders/sent.rs`).

## Settings the window applies

Settings keeps its choices in `layout.toml`.
`apply.rs` applies them to Rune and the desktop. It looks when
`Prefs::revision` moves (every kept change bumps it), once per change and
only for what differs from what was last applied: while nothing changes,
`Window::poll` makes one comparison and reads no pref, loads no font and
asks Rune for nothing.

| Setting (`layout.toml` key) | What the Rune window does |
|---|---|
| Text size in chat (`chat_text_size`, older `text_size`) | `Look::size` (`look.rs`'s `Chat`) scales the message type scale (`body`, `name`, `small`, headings) in one place; the message, markdown and composer views read it, and a row grows with its text. `markdown.rs`'s memo is keyed on it. The default is 16 px with a 22 px line height. A theme's own colours replace the look, so `sync_prefs` puts the size back each poll (one comparison) |
| Space between message groups (`message_group_spacing`) | The top padding of a message that starts a group (16 px Default, none Compact until chosen) |
| Font files (`ui_font_files`) | Read on a thread (`Inbound::Fonts`), registered with `Tx::add_font`, and put in front of Rune's sans slot (`Tx::set_font_families`, ending in DM Sans, the window's own, for the glyphs a file lacks), so the whole window changes at once, with no restart. Code stays in the mono slot and emoji in theirs. Reset puts the sans slot back; a file that isn't a font is named in the note on Appearance. Rune keeps registered bytes in memory and has no way to unregister them, so removing a file frees nothing until the next start |
| Font smoothing (`font_smoothing`, older `font_antialiasing`) | `App::font_smoothing` at start and `Tx::set_font_smoothing` on change: Grayscale is Rune's `WindfoilChromium`, Subpixel `WindfoilRgb` (per subpixel where the GPU blends that way, grayscale elsewhere). Rune has no text without antialiasing, so None is `Hinted`, the crispest mode (whole-pixel pens, light autohint) |
| Reduced motion, Sync with the desktop (`reduce_motion`, `sync_reduced_motion`) | `Window::motion_reduced`: the person's choice, or the desktop's while synced. Held on Rune's own transitions (`Cx::reduced_motion`), the window's among them ([Motion](motion.md)), and on animated pictures |
| When animated pictures play (`animate`) | `Window::sync_images` tells `pictures/playing.rs` which move: all, the one under the pointer (On hover), or none (Never, reduced motion, and While Icebreak is focused without the focus). One that may not move shows its first frame and keeps no decoder; the choice shows at once, and under On hover each picture hears the pointer itself |
| Protect contrast (`protect_contrast`, on by default) | `contrast.rs`, in every look made from a theme (`Look::of`): a button's words turn white or black where the theme's read poorly on the accent or danger colour and the other reads clearly better, and the text colours are brought towards the strongest only as far as each needs on the worst of the chat's, sidebar's, rail's, raised, panel's and field's grounds. Contrast is APCA's, which has white above black on a mid red, where WCAG 2's ratio has it the other way round |
| Which kinds of picture animate (`animate_gifs`, `animate_stickers`, `animate_emoji`, `animate_other_images`) | `pictures::set_playing` reads the four flags once per prefs change; `pictures::image_as` and `image_kind` take the picture's `Kind` (an attachment is a GIF, or a sticker where placed as one; custom emoji in text and in the picker are emoji; the sticker and GIF pickers their own; avatars, banners and icons other), and a kind that is off keeps its first frame and starts no decoder. The first picture to show that moves starts their clock (`pictures::tick`) |
| Let others see when you're typing (`share_typing`) | `Client::share_typing`: the core's typing command isn't sent to the backend while off |
| Transparency (`see_through`) | `Prefs::refresh` reads it again on a change, so the window turns transparent, and the desktop blurs behind it, at once (`Tx::set_window_transparent`, `set_window_backdrop`), and at start in `WindowOptions`. It stays solid where the CPU draws or the desktop has no protocol |
| App icon (`application_icon`) | `rune::set_app_icon` on change, which Rune puts on windows opened after it (a window closed into the tray comes back with it) |
| Tray icon (`tray_icon`, `tray_uses_application_icon`) | `Tray::set_icon` on change, with the unread dot kept |
| Title bar (`system_title_bar`, `discord_bar`) | `titlebar.rs` reads `system_title_bar` once at start: with it off (the default where the desktop draws none, and on Windows) the window opens without the desktop's frame (`App::titlebar(Titlebar::new(h).own_frame(true))`) and `view/title_bar.rs` draws the band, which Rune adds the window's buttons to. A switch of the frame shows from the next start, as the frame is chosen when the window is made. `discord_bar` follows at once (`Cx::titlebar_height`): the bar holds Back, Forward, the place, the Inbox (32 pt), or, in an own frame, a slim band (22 pt) with them in the conversation's header; under the desktop's frame Discord's bar sits under it, or none. Full screen, a video or call stage over the window, the compact layout and a touch screen hide it |
| Scroll speed (`scroll_speed`) | `App::wheel_line` at start, from Rune's 120 points a notch on Linux (40 elsewhere; Windows asks the system, which isn't known here, so a speed other than 100% there starts from 40). Rune has no way to change it while running, so a new speed shows from the next start |

Saved by Settings and not read by the Rune window yet, with why:

- Readable text and text glow
  (`readable_text`, `text_glow`), animated theme changes
  (`theme_transitions`), a theme's performance (`theme_performance`),
  the boost
  goal (`boost_goal`), the
  other people's profile cosmetics (`profile_effects`,
  `decorations`, `nameplates`, `moving_cosmetics`,
  `name_colours`, `server_tags`, `profile_frames`, `badges`,
  `profile_backgrounds`, `card_connections`) : each belongs to a feature the Rune view
  doesn't have yet, and its row on Settings only keeps the choice.

## What it does so far

- Sign-in: linking Discord by a password form and the code it asks for, by
  QR code (drawn from the core's address once per code), a pasted token behind "Use a token", the keyring question,
  the captcha, and the local preview, each drawn from the network's sign-in
  flow. Where Matrix is registered the screen offers its form (homeserver,
  Matrix ID, password) too, with the device-verify banner above a
  conversation until the device is trusted.
- The rail & navigation: Direct Messages, servers with mention badges and
  icons/initials, **Add Server** (`+`) and **Discover** (`🧭`) buttons,
  Quick Switcher (`Ctrl+K`), and `Alt+Left` / `Alt+Right` navigation
  history.
- The sidebar: server header menu (Invite People, Create Channel, Browse
  Channels, Leave Server), collapsible categories and channels, **Browse
  Channels**, **Friends** and **Requests** screens, **New DM** modal,
  unread/mention marks, DM avatars, voice dock, and the account bar with
  status/custom status popover.
- The sidebar's server extras (`crates/icebreak-rune-server-admin/src/area/server_admin.rs`, `sidebar_rows.rs`,
  `crates/icebreak-rune-nav/src/sidebar_top.rs`, `crates/icebreak-rune-server-admin/src/boosts.rs`): a server's pinned channels, its
  Voice and Text headings where its network has no categories, the voice
  channels this account doesn't follow under Active now (Show All / Hide
  Voice Channels), the boost goal, the Events and Server Boosts rows with
  the boosts dialog, the DM filter, the empty-list notes, and Wave,
  OFFICIAL and Create invite on rows. The member list's Activity panel is
  `crates/icebreak-rune-people/src/activity.rs`; the MFA prompt keeps Discord's ten-second wait before
  a backup code (`mfa_left`).
- The conversation: header (buttons named and worded as Discord's: voice
  chat toggle, Start/Join Voice Call, Start Video Call, Threads, the
  notification bell with its mute and levels, Pinned messages, Add friends
  to the DM or group, member list (a group's with its count), profile, Search in the
  server or room, Inbox; a group's name opens Edit Group); the
  banners under it (`problems.rs`: news such as "Message forwarded.", which
  Dismiss closes, and Discord stopped / relink); grouped messages, replies,
  reactions, "(edited)", author avatars, inline attachment previews,
  image viewer lightbox, polls (voting + ending confirmation + poll
  creator modal), forwarding modal, a pins popover and search results under the channel header, detached
  timeline Jump-to-Present bar, typing indicators, mention autocomplete
  (`@`/`#`), composer quick tools (`+`), and per-room drafts.
- Around the messages: the unread banner (Mark as Read, jump to first), the
  NEW marker, Earlier/Newer messages edges and the welcome blocks of a
  channel or DM; a right-click menu on a message (and, on a picture or
  video, Copy Image/Save/Copy Link/Open Link) with Del and letter
  shortcuts; who reacted in a reaction chip's tooltip and in the Reactions
  window; invite and thread cards; delivery states (Sending, Not sent with
  Retry/Cancel), ephemeral and forwarded lines, and the emoji picker's
  targets (composer, a reaction, a status).
- The desktop composer picker focuses search when a tab opens. Escape or
  a click outside closes it. The hand beside emoji search sets the preferred
  skin tone for supported emoji. Add Emoji opens the server’s Emoji settings
  when the account can create or manage expressions there. Hovering a custom
  emoji or sticker shows its artwork and source in the footer.
- Message bodies, embeds & bot components: shared Markdown parser with
  headings, quotes, lists, inline styles, fenced code, coloured mentions,
  spoilers, blocked/ignored reveals, link confirmation, and interactive bot
  message component cards (buttons, select menus, and `INTERACTION_MODAL`
  forms).
- Threads & Forums: message thread cards, thread list panel, right-hand
  Aside thread panel with synced draft/reply, the New Thread form (name,
  private switch, first message, the leave question), and the Forum channel
  view with its Sort & View menu, tag filters, list or gallery cards, the
  New Post form with tags and guidelines, and the post bar.
- Voice & Calls: the dock, the stage, its controls, the popups that open from
  them, a DM's call over its messages, the incoming call card and the voice
  channel switch modal. `docs/client/calls.md` has the Rune section.
- Server lifecycle & Discovery: Create Server, Join Server (with invite
  lookup & preview), Invite People, Leave Server/Group, Channel create /
  duplicate / delete modals, Server Discovery search/categories, Browse
  Channels, and Onboarding / Rules Screening.
- Server Settings (server header menu → Server Settings, for an account
  that may change something): the pages this account may open, under
  Discord's groups, with Delete Server for its owner; Server Profile (name,
  icon through the system's file dialog, description), Engagement, Boost
  Perks (banner and invite background), Members (search, order, pages,
  each row's moderation), Invites with Security Actions, Safety Setup,
  Audit Log and Bans, Roles, Emoji, Stickers, Soundboard, Integrations and
  Server Template; Discord's unsaved-changes bar, reddening when
  leaving was refused; Delete Server and Transfer Ownership dialogs. The
  core holds every page (`ServerSettings`); the window keeps only the
  fields being typed and the open dropdown, and lets go of them as the
  settings close.
- The person dialog (`AppState::person_dialog`): notes, nicknames,
  unfriending, blocking, and a member's Timeout (with its length), Kick and
  Ban (with how much of their messages go), each with the reason for the
  audit log. A member's menu, in the member list or on Members, offers the
  moderation the core lists for this account.
- People, Inbox, Settings & Security: virtualized member list, profile
  cards (bio, roles, badges, connections, mutuals, notes, block/friend
  actions), Friends & Requests screens, Inbox panel (Unreads & Recent
  Mentions with filters, and For Later), MFA verification prompt modal, and Settings
  modal (`Ctrl+,`) persisting theme & layout preferences to `layout.toml`.
- The desktop: the tray icon with its dot for unread mentions and direct
  messages, and its menu (Open Icebreak, Restart, Quit; Disconnect during a
  call); closing into it; notifications, which open their conversation;
  Icebreak's sounds; a later start bringing the window forward with the
  Discord link it was given; the Linux launcher's unread count; copying a
  picture. Settings has Notifications (on, and whether they say what
  messages say) and Window (starting at sign-in and minimized, Close to
  tray); Advanced has Discord's links, the log level and the log. Push to
  talk (Voice: on or off, its keys and release delay) and Keybinds (add
  one, choose its action, record its keys, turn it off, remove it, and the
  window's own shortcuts as the shared keymap lists them); toggling keybinds mute, deafen and switch push to talk.
  About: the build (Copy version), what the last look at the releases
  found, an update's progress, the release's notes, Update and restart,
  View release, Skip this version, Check now, Check for updates and
  nightlies, and Icebreak's links.
- Your account: the footer card opens the account popover (status, custom
  status dialog, Switch Accounts, Copy User ID, User Settings), Manage
  Accounts, and the mic and headphone carets open a device menu
  (`crates/icebreak-rune-people/src/status/`, `accounts.rs`, the calls'
  `popups/device.rs`). Settings → My Account
  shows the username dialog and sign-out; Connected Apps links services,
  turns their profile and status display on, and deauthorizes apps after
  asking; Profiles (and Edit Profile on the popover) is the profile editor
  in `crates/icebreak-rune-people/src/profile_editor/`: the card with its styles column, the Server Tag
  picker, unsaved-changes bar, Settings' tabs and per-server profiles, and the
  Display Name Style window (`crates/icebreak-rune-people/src/name_style.rs`). Pictures come from the
  system file dialog through the pump (`Inbound::ProfilePicked`). The editor
  takes a hex code for the banner and name colours.
- The full profile (`crates/icebreak-rune-people/src/profile_full.rs`, from View Full Profile or a
  mutual count on the card): the card down its left, and Board, Activity,
  Wishlist and the mutual friends and servers as tabs, each asking Discord
  once when it opens and showing Discord's words while it's empty
  (`profile_tabs.rs` draws what the tabs and the editor's share,
  `profile_look.rs` works out the tabs, counts and offers). The card also
  says Friends Since, Member since for a connection, the call someone is in
  and its Join, and keeps Copy User ID under More actions. One's own has
  Edit Profile there, which closes it and opens the editor.

The fake Discord server with `--extra 100 --images 3` supplies an image
for every third extra message in the general channel.

![Markdown and inline previews in the Rune timeline](../images/rune-attachments.webp)

POST to the fake’s `/_control/embeds` endpoint to see article previews and
the status bot’s card with a thumbnail, code and inline fields.

![The status bot’s card in Rune](../images/rune-embeds.webp)

## Compact layout

In a window narrower than 700 points (`window::mobile::BREAKPOINT`), and on a
touch screen lower than 500 points (a phone on its side), the window draws one
page at a time instead of the rail, the sidebar, the conversation and a panel
side by side. One function, `window::mobile::is_compact`, decides;
`view::mobile::note` records
the window's width and safe area (and the keyboard's inset) once per view for
the handlers that run between views, so `Window::compact()` and
`Window::side(wide)` agree with what was drawn. The window's smallest size is
360×480, so a desktop window can be dragged narrow enough to see it.

The pages, from the bottom:

- **Home** (`Pane::Home`, where a phone starts): the rail and the channel
  list side by side, the list taking the width the rail leaves
  (`Window::sidebar_width`).
- **Conversation** (`Pane::Conversation`): the open room, or the Friends,
  Browse Channels, Discover or onboarding screen that takes its place. Its
  header is `view::mobile::header`: Back, the name and a More button. More
  opens a bottom sheet holding the desktop header's own buttons (Search,
  Threads, Notification Settings, Pins, Members, Inbox) as rows with their
  names, so each keeps its own conditions and
  press; the sheet closes once what it opened shows, on its scrim and on
  Back. A DM's call buttons stay in the header.
- **A panel** (Inbox, a profile, Pins, Search, a thread, the thread list, a
  new thread, the members) is a layer over the conversation that the core and
  `roster.open` already keep. In the compact layout it takes the whole page,
  in place of the conversation (`mobile::panel_open`, `Window::side` for its
  width). A panel added to the workspace in `view::view` is added to
  `panel_open` too. Each panel's own header is `Window::panel_head`, which
  starts with Back on a phone, and ends in `Window::panel_close`, the
  desktop's X, which a phone's has not; a new panel header does the same.
- **A dialog** never draws wider than the window, scrolls where it is taller
  than what shows, and has its own button that closes it, since iOS has no
  Back (the desktop's outside click is not enough). It takes one of
  these forms, and a new dialog uses one of them:
  - a page under the safe area: `kit::modal_card` (the new-DM, poll, select,
    bot-form and add-people dialogs), or `profile_kit::page`, which
    `profile_kit::modal` becomes on a phone (Manage Accounts, the username,
    status and name-style dialogs) and which Edit Profile and the full
    profile lay out in one column with Close over it;
  - a card narrowed to the window (`Window::card_width`, `card_height`),
    its middle scrolling between the title and the buttons
    (`Window::scrolling`, as `modal::panel` and the server dialogs' frame
    do) and kept clear of the system's bars and keyboard (`Window::clear`).

  A link's question (`link_tip::leaving`) is a dialog over everything; a phone
  shows the whole address in it, and the desktop one line with the rest in its
  tooltip.
- **The image viewer** covers the whole window and draws inside the safe area.
  The file's name has its own line, and the buttons wrap below it, with Share
  where the system has a sheet for it. A finger pinches to zoom (up to four
  times) or double taps, drags a zoomed picture about, and pulls a fitted one
  sideways to step to the next. A click or tap beside the picture closes it.
- **Settings, Server Settings and Channel Settings** are two pages under a Back
  bar (`view::mobile::sections`): the list of sections, then the chosen
  section's page. A section row sets `mobile.detail` (`show_section` for
  Settings), and Back returns to the list through each screen's own Escape
  (`mobile_detail_back`), then closes the screen. The list is
  `mobile::section_list`, which Back finds scrolled to where it was left.
  A page has no X on a phone, and the list doesn't open a page's parts under
  its row. Keybinds, Window and Games
  are not listed on a phone. A server's unsaved changes stay in its draft while its
  list shows, and leaving still nudges the bar once the list is left.
- **A menu** (`crates/icebreak-rune-people/src/menu`) is a sheet from the bottom with the rows across the
  window, 44 points high; a row's submenu replaces the rows under a Back row,
  opened by a press and not by hovering, and Back (Escape) leaves it before it
  closes the menu. The call's popups are such sheets too
  ([calls.md](calls.md#on-a-phone)), and so are a message's and a picture's
  menus, the composer's +, the account card, the microphone's and headphones'
  devices and the header's bell (`mobile::bottom_sheet`; a press on the scrim
  over it closes it). The emoji, GIF and sticker picker and the app launcher
  take the window's width at its foot. The info cards still open beside what
  they are anchored to.

`view::view` builds the same workspace in both layouts and asks
`view::mobile` at each piece (`home`, `skip_main`, `under`, `over`, `frame`), so a feature
ported to the desktop layout is on the phone. The page stack is the window's,
not the core's: `AppState.selected` stays, so drafts, history and unread
marks keep working. Actions that open a conversation or a screen beside it
push Conversation (`Window::mobile_enter`, in `dispatch`); a wide window keeps
Conversation, so narrowing it keeps what is open. The sign-in screen notes the
window's size too, for its own layout, but the page stack waits for the preview
or an account (`Window::mobile_sync`).

**Tablets.** Android and iOS set `Mobile::touch`, which a test sets to draw as
they do. A tablet or an unfolded phone wide enough (`is_compact`) draws the
desktop's columns, and turning it or splitting the screen switches between the
two while it runs: the conversation keeps its draft and its scroll place,
because on a touch screen both layouts wrap the pages the same way. What a
finger needs stays at any width (`Window::fingers`): targets 44 points high,
a Return that adds a line beside a Send button, a message's menu from a long
press and no hover toolbar, and no keyboard hints. What the screen needs stays
too (`Window::touch`): the safe area and keyboard insets, the system bars'
icon colour, and no title bar, whose Inbox button is a tile under the DM home
in the rail on every touch screen.

<a id="swiping"></a>
**Swiping.** On a phone a finger drags the conversation off to show Home, and
drags it back from Home (`mobile/swipe.rs`). The page follows the finger
through a `Live` offset, so no view runs while it moves; let go past a third
of the width, or flicked, it glides across, and otherwise it glides back.
Reduce Motion drops the glide. Back glides the same way. A panel, the "more"
sheet and anything that scrolls sideways keep their own drags.

<a id="pulling-a-message"></a>
**Pulling a message.** On a touch screen a finger pulls a message to the left
to reply to it. It follows the finger by a `Live` offset
(`icebreak-rune-kit/src/mobile/pull.rs`), and the room it leaves shows what
letting go does: nothing yet, Reply, and farther on Edit for this account's own
message or Add Reaction for another's (`message_pull.rs` in
`icebreak-rune-timeline`, which follows what the account may do). Reaching each
is felt, the farther one more strongly, and a message pulled back does
nothing. To the right the same drag still goes Home.

**Holding and feeling.** A long press opens a message's, a picture's, a
person's, a channel's or a server's menu. A server, folder or channel that may
be moved is lifted by the same hold: let go where it was lifted it opens its
menu, and dragged away it moves (`Window::held_in_place`). Opening a menu this
way and reacting are felt (`mobile/felt.rs`, Rune's haptics, which follow the
system's touch feedback setting). Settings → Accessibility → Vibration
(`vibration`) turns them off, or adds sending, swiping to another page, and a
call's join, leave, mute and deafen.

**The system's settings.** A touch screen's text size grows the whole view on
top of the zoom level, as far as leaves 320 points across
(`zoom::text_factor`), and its reduce motion setting is followed until
Settings → Accessibility says otherwise. Both apply as they change.

**Back is Escape.** The Back button, the Back key and Android's Back (which
Rune sends as `Key::Escape`, through `App::on_key`) all run
`Window::escape`, which closes the topmost of the dialogs, menus, panels and
composer states and, last, steps the stack out of the members page, the
sheet and Conversation (`mobile_escape`). On Home it closes nothing, and
Android leaves the app. `App::on_back_gesture` is set to
`WindowKeys::on_back_gesture`: Android hands the system's Back to Rune only
when the window has a handler, and a gesture it declines falls back to Escape.
It declines unless a field has the focus. A field keeps the focus after the
system puts its keyboard away, and would take Escape only to let that go, so in
the compact layout the handler lets the field go and runs Escape's chain
itself, and one press leaves the page.

**The keyboard and the system's bars.** Rune brings a focused field's caret
line above the on-screen keyboard. A scrolling part that holds fields keeps
`Window::field_margin` around what it reveals, so the whole field shows. A
field a message is written in takes `Window::message_input` or
`message_field`. The status and navigation bars' icons follow the theme under
them, dark over a light one and light over a dark one, whatever the system's
own setting (`Window::sync_system_bars`).

**Permissions** (`permissions.rs`). On a phone the microphone's is asked
before it is first opened: the actions that join or unmute, a click on a
voice channel and calling someone included, and recording a voice message
(`Window::opens_microphone`), wait in `Window::dispatch`, and the mic test in
`Window::with_microphone`, while `Desktop::ask_microphone` shows the system's
prompt. They go ahead on `Heard::Microphone`, allowed or not, since the core
and the Voice page already say when the microphone won't open (a phone's call
screen says it too, [calls.md](calls.md#in-the-background)). The Voice
page's meter alone asks nothing and waits until it is allowed. Notifications'
(Android 13 and later) is asked once an account is linked, through
`rune_notify::request_permission`. `icebreak-mobile` implements the prompt in
`IcebreakActivity` and forwards the answers; `rune_notify` asks through the
activity, which `initialize` hands it (`rune_notify::android::init`) and
`onDestroy` takes back, and without it no dialog shows.

**Saving.** A phone's file picker may give a handle with no path (Android's
documents). An attachment or an exported theme is then written into the
window's staging folder and streamed into the handle (`saving.rs`).

Tests are in `src/tests/mobile_*.rs` and `mobile_fit/`, at 390×844:
`mobile_fit` opens the dialogs and pages and fails on whatever hangs past an
edge or can't be closed. A new dialog gets a case there. Screenshots at
that size: `ICEBREAK_RUNE_ARGS="--snap shot.png --settle --size 390x844"
./target/fast/icebreak --preview`, in a build with `icebreak-rune/tooling`.

## Still to port

Most of the desktop client is ported to `icebreak-rune` (animated GIF/APNG/WebP/Lottie
pictures with reduced motion, group DM composite icons, custom emoji bitmaps,
uploads/drag-and-drop/clipboard paste, attachment downloads, full expression picker,
slash command builder, voice/video playback with volume and fullscreen overlay,
video calls/camera preview/screen share/device selection, Server Settings' Roles, Emoji,
Stickers, Soundboard, Integrations and Server Template pages, channel permission
overrides, Sounds/custom sound sets/Streamer Mode, cross-platform `rune-shell` taskbar
badge, `Tx::open_url`, `rune::login_item`, `rune::set_app_icon`, `App::windowless()`
tray start, `rune::power::system_idle_time()` away detection, and
`ICEBREAK_UI_TEST_CONTROL` for `scripts/ui-session`).

Not done yet:

1. Recording Mouse 4 and 5 in a keybind (other apps' mouse buttons are heard once bound).
   What Rune can't draw or hear yet: a theme package's art, fonts, sounds and
   motion, a recorded unidentified key ("Unknown key"; Rune hears
   identified keys only), font smoothing's restart note (Rune's smoothing is its own
   pipeline, switched live), the GPU-failure banner (Rune opens on the CPU painter and
   hands over to the GPU, with no failure to report) and the Debug-only sign-in labels.
2. What a plugin's manifest changes in the window's colours and sizes, its menus beyond a place's and a person's, its pane tabs, the rail column and its folding of panes (see [rune-parity.md](rune-parity.md)).

## Single instance and links (Rune)

The data folder's one Icebreak is Rune's `single_instance`. `main` asks first
(`rune_window::claim`, which calls `icebreak_rune::claim_instance`), before the
background runtime or any window, and ends when another Icebreak already
runs there:

- The name is the app id for the usual data folder (so a `DBusActivatable`
  desktop entry reaches it) and the id plus `.d` and a hash of the folder
  for another, so each folder is its own and `--data-dir` always starts.
  Settings → Window → "Allow multiple windows" skips the claim; the preview
  never makes one.
- Linux: the first process binds `$XDG_RUNTIME_DIR/rune-instance-<id>.sock`
  and serves `org.freedesktop.Application` on the session bus; a later
  start sends its arguments and activation token (`XDG_ACTIVATION_TOKEN`,
  `DESKTOP_STARTUP_ID`) and ends. The token goes to the window that opens
  or comes forward (`AppHandle::open`). Windows: a named pipe, and the first
  process lets the later one take the foreground.
- `rune::url_schemes` names what counts as a link, so a flag's URL isn't
  one: Icebreak's own and each registered network's (`Network::schemes`,
  `discord` for Discord; `desktop_scheme::schemes`), which Settings claims
  and `--release-discord-links` gives back. Rune delivers those to `on_open_url`
  (`links.rs`), which sets the link to open once Discord is online and
  brings the window forward. A start's other arguments reach
  `on_open_args`, which finds the web links the schemes leave out
  (`https://discord.com/channels/…`) and keeps `--background` from
  raising anything: a later `--background` without a link does nothing.
  `on_reopen` opens a window closed into the tray when the
  system asks to reopen (D-Bus `Activate`, the Dock). `on_open_files` is
  unset: the system opening a file isn't something Icebreak does.
- Before Icebreak starts itself again (Restart, an update) it calls
  `rune::release_instance()`, so the next start claims the folder at once;
  on Windows the replacement starts before this process exits.

Settings → Window → "Open Discord links in Icebreak" claims `discord:` and
`icebreak:` through `AppHandle::claim_url_scheme`, and gives each previous
handler back with `restore_url_scheme` when turned off. The tokens Rune
returns wait in `url-scheme-previous` in the data folder.

`--release-discord-links`, which the Windows installer
(`packaging/windows/icebreak.iss`) runs on uninstall, gives `discord:` links
back from the kept tokens without a window (`desktop/release.rs`, through
`rune_shell`'s window-less scheme dispatch). `main.rs` keeps `--open-link` and
its Windows quoting.

To try it under `scripts/ui-session`: start it with `--discord` (the preview
never claims the folder), then `do 'again LINK'` starts a
second Icebreak on the same folder and says how it ended: exit 0, the link open
in the first, which keeps its window closed for `again --background`.

Audio is in `icebreak-core` (`audio_io`) and uses cpal, libpulse or WASAPI by
platform (see [Sound backends](../voice.md#sound-backends)).

## What plugins change in the window

`crates/icebreak-rune-plugins-ui/src/look.rs` holds what the enabled plugins' manifests ask of the
window's own interface, taken again whenever the core says the plugins
changed (`Effect::Interface`, `Client::take_plugin_interface`, then
`Window::refresh_plugins` in `crates/icebreak-rune-plugins-ui/src/look/on.rs`). It reads the manifests of
the development folder and the store's enabled ones through
`icebreak_core::plugins` (the same API for either runtime), checks and merges
them with `ui::check` and `ui::derive`, lays the running plugins' hidden
parts over them, and gives the slots the plugins' names, which is what lets
their toasts, banners and dialogs draw. A plugin whose look the person turned
off (`plugin_looks_off`) or that is off where they are keeps only what it adds.

- Hidden parts (`Window::plugin_hides(Part)`): the rail, the channel list, the
  conversation's header, the account panel, the member list, the account's
  name, the typing line, a channel's welcome, the composer's +, GIF, sticker
  and emoji buttons and a message's Reply, React and More.
- Buttons: a plugin's rail items are tiles at the rail's foot (the label's
  first letter), and its header buttons follow the header's own. Both tell the
  plugin `Input::Menu` with the open conversation as the target. Their tips say
  which plugin they are.
- Menus: `plugin_edit_place_rows` and `plugin_edit_person_rows` hide, relabel
  and move the built-in rows named in `ui::EDITABLE_ROWS`, and add the plugins'
  rows under a line, each with its plugin's name under it (`Act::Plugin`).
- Colours (`crates/icebreak-rune-plugins-ui/src/look/dress.rs`): the manifests' `ui.colors` and the running
  plugins' `ui.set_colors` are laid over the person's `Look` by token, once the
  text-on-surface check (`ui::unreadable`) has left out any that would make
  text hard to read. Rune's `Look` holds 17 of the 37 tokens (rail, sidebar,
  chat, raised, field, hover, active, line, text, secondary, muted, faint,
  accent, on-accent, avatar, and the locked danger pair); a plugin's colour for
  another token is accepted and not drawn. The person's own look is kept
  (`Worn`) so a plugin going away, a theme chosen, or a screen no plugin may
  restyle (sign-in, the security question, a plugin's consent, the leave-for-a-link
  question, Settings → Plugins) shows it as it was. `Window::sync_look` runs
  after `sync_prefs` each poll and tells the core the person's own colours
  (`Action::ThemeColours`), which `ui.colors()` returns to a plugin.
- Sizes: `Window::plugin_size(Sized)` gives `sidebar-width` (channel list),
  `members-width`, `channel-row-height`, `message-gap` (half above and half
  under each message) and `message-group-gap` to the views that read them, and
  `text-size` becomes messages' text size (`Window::shown_chat`, which
  `sync_prefs` uses in place of Accessibility's size while a plugin sets one).
- Other menus (`crates/icebreak-rune-plugins-ui/src/look/surfaces.rs`, rows built by `crates/icebreak-rune-plugins-ui/src/look/rows.rs`,
  which also edits any menu's built-in rows through the `Editable` trait):
  a message's menu (`crates/icebreak-rune-timeline/src/message_menu.rs`) gets the plugins' `message` rows,
  a voice message's its `voice_message` ones, and its Pin, Copy Message Link
  and Copy Message ID rows can be hidden, relabelled or moved; the composer's
  own field menu gets the `composer` rows through `El::field_menu`; the
  composer's `+` tools bar gets a button for each `attach` row; a picture's
  right-click menu (`crates/icebreak-rune-timeline/src/media_menu.rs`) gets the `image` rows (a sticker's the
  `sticker` rows, by the sticker's id); a reaction chip's right click opens a menu
  of the `emoji` rows and a role in a profile's of the `role` rows
  (`Window::open_plugin_rows`). A row names its plugin under it, and an emoji
  row tells its plugin what the emoji is.
- Kit icons (`crates/icebreak-rune-plugins-ui/src/kit_icons.rs`): every name in `ui::ICONS` is one of
  Icebreak's own SVGs (`assets/icons/ui`), the window's own statics from
  `crates/icebreak-rune-kit/src/icons.rs`, drawn tinted by `rune::icon`. A rail
  item or header button that names one draws it in place of the label's first
  letter or the label; a menu row (`Row::icon`) and a widget tree's Icon and
  Button cells draw it too, a button's text then being its tip.
- Pane tabs (`crates/icebreak-rune-plugins-ui/src/tabs.rs`, `ui.set_tabs`): a strip over the conversation
  (above its header) or under the composer, as the plugin says: 32 px of tabs
  that scroll sideways, an add button, and a 28 px row of bookmarks under them.
  A tab shows its number badge (`numbers`), its face (the plugin's kit icon or
  Discord picture, else the room's: a DM's avatar, a speaker, a hash), its
  words up to `width_percent` of 200 px, the plugin's or the room's mention
  count or unread dot, and an X. The open tab is raised with an accent border.
  A click opens its room (`opens_rooms`) and tells the plugin `tab_select`; the X
  and a middle click `tab_close`, the plus `tab_add`; a tab dragged by Rune's
  payload drag shows an accent bar where it would land and tells `tab_reorder`;
  a right click opens the plugins' `tab` rows. Pictures from Discord's CDN are
  asked of the picture store with `Window::load_strip_pictures`; a picture from
  anywhere else isn't fetched, and the tab shows its room's face.
- The rail column (`crates/icebreak-rune-nav/src/plugins/column.rs`, `ui.set_column`): a column as wide as the
  rail, on the rail's ground, between it and the channel list, made of the
  rail's own tiles (`crates/icebreak-rune-nav/src/rail/mod.rs::tiles`) from a rail that has the column's
  folders open (`rail::items` with `Folders`); the folders it lists stay shut in
  the rail (`Window::plugin_taken_folders`, which the rail's key hashes). Its
  entries are folders (with their face when `folder_faces`), servers, lines and
  the plugin's tiles (an `https://` picture, a count badge as mentions, other
  words as an unread dot). A tile does what the rail's does and the plugin hears
  `column_click` (`server`, `folder` or `item`); the column's tiles aren't
  dragged. `ui.open_folder` opens or closes a folder as a click would.
- Folded panes (`crates/icebreak-rune-nav/src/plugins/fold.rs`, `crates/icebreak-rune-nav/src/plugins/sliver.rs`, `ui.fold_panes`): the
  channel list and the member list shrink to a sliver of `width` px: the list's
  row icons (bright while unread, with the unread notch, the mentions on the
  corner and a green dot where someone is in voice), the server's icon where the
  header was, or the member list's faces. Resting the pointer on a pane for
  `open_ms` unrolls it (Rune's `hover_delays`, `animated_width` over
  `animate_ms`) and it folds `close_ms` after the pointer leaves. With `over` it
  unrolls over the chat from a layer above the page (`plugin_fold_overlays`),
  with a shadow when asked, leaving the chat where it is; otherwise it takes its
  room. A pin at the head of the unrolled pane (`pin_button`, or `ui.pin_pane`)
  keeps it open in its room; the plugin hears `pane_fold` when a pane unrolls,
  folds, is pinned or unpinned. Not folded: a pane in a compact window.
- Row drags (`crates/icebreak-rune-plugins-ui/src/row_drag.rs`, `row_drags: ["beside"]`): while a plugin takes
  them, a channel, thread or DM row of the sidebar that can show beside the open
  room (or the open room itself) is dragged by Rune's payload drag
  (`Window::plugin_row_drag`, which `crates/icebreak-rune-nav/src/channels.rs` calls on each row). The
  conversation's right half lights as a drop zone (`plugin_row_zone`, a layer in
  the conversation) while a row is dragged, and a row let go there tells the
  plugin `row_drop { room, zone: "beside" }`; the plugin answers with
  `ui.open_beside`, which shows in the right panel (`crates/icebreak-rune-timeline/src/aside.rs`). A row
  carries one payload, so the sidebar's own channel drag has to carry the room
  too for this zone to take it.

Times: message times are worked out in the view (`crates/icebreak-rune-kit/src/times.rs`) on the
clock Settings chose, 12-hour, 24-hour or Auto (the system's, read once by
`crates/icebreak-rune-kit/src/system_clock.rs`), with seconds when `clock_seconds` is on. A time shown
isn't moved on when the minute or the day turns until the view is built again.

## Theme packages

A package's colours and window look are applied by `crates/icebreak-rune-settings/src/settings/theme`. Its
art is drawn by `crates/icebreak-rune-kit/src/theme_art.rs`: `Window::sync_art` reads the chosen installed
theme (`Themes::installed_and_refused`, resolved for the mode and the options
chosen) when the theme or its options change, and decodes each layer whose
source is a picture in the theme's folder, once, at most 1600 px a side. Each
surface's layers (`rail`, `sidebar`, `chat`, `members`, `header`) are the first
child of its pane (`Window::art_under`, key `art/<surface>`): over the pane's
ground, under its content, filling it by the layer's `cover` (fill), `contain`
(fit) or `stretch`, with its `opacity` and `dim`; a layer with a `size` is
drawn at it, placed by `position` at the start, middle or end. Not drawn:
`tile` layers, procedural textures, `blur`, `blend`, `drift`, sprite
`frames`, `reserve`, overlays, glass, text looks and glow, readable text,
transitions, particles, events, foil, composer keys, package sounds and
`chrome` words, a theme's tree sidebar, a resizable rail, tiles and foot art,
and the `window` surface (every pane has an opaque ground). Fonts are the
fonts area's.
