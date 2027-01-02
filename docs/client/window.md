# The window and the desktop

## Building and running

A plain build makes the `icebreak` executable: the Rune window with Discord,
Fluxer and Matrix.

```sh
nix develop path:./nix --command cargo build --profile fast
target/fast/icebreak --preview
```

With Matrix in the build, the sign-in screen offers Matrix's form beside
Discord's way in. `--data-dir`, `--preview`, `--stream-worker`,
`--background`, `--release-discord-links` and a `LINK` work in both.

The window draws on the GPU and falls back to Rune's CPU painter by itself
when no GPU starts. Settings → Advanced → Render with the GPU turns the GPU
off from the next start (`software_rendering` in `layout.toml`), which
Advanced's Restart Icebreak makes, and `--renderer gpu|software` chooses for
one start over the setting. With software chosen, only the CPU painter
draws. `RUNE_CPU_FIRST` overrides both, for debugging. The window has no
banner for a failed GPU start: it opens on the CPU painter and hands over to
the GPU.

Under the private test display, `scripts/ui-session start --bin
target/fast/icebreak` runs a built binary on the preview, and with
`--discord` against the fake Discord. It reads the
window-control file (`ICEBREAK_UI_TEST_CONTROL`, `control_file.rs`):
`stats` logs the allocator's figures, `trim` gives back
free heap, `memory short|pictures|previews|rest|status` forces or shows what
[running short of memory](../memory.md) does, `hide` and `show` hide and show the window, `close` and `quit`
end it, `destroy` drops the window without giving its memory back,
`open` and `create` open it as the tray's Open Icebreak does, `theme ID`
chooses a theme and keeps it, and `stage`, `stage-aside` and `pick` go to
the core. `gifs …` opens a picker, moves its list and meters how its pictures
play ([how to measure it](../measurements/README.md#the-pickers-pictures)). The window runs only lines written after it started, so a
Icebreak that restarts itself in place (the tray's Restart) doesn't run the
session's earlier commands again.

## The window and the desktop

The client lives without a window: closing to the tray drops the window and
every picture made to draw (`pictures::Pictures`), and the tray's Open
Icebreak makes a new one. Rune keeps running while it's closed
(`App::keep_running`).
`src/desktop.rs` fills in the window's desktop with what Rune doesn't give:
starting at sign-in, Discord's links, the window's icon and updates, through
`icebreak_core::desktop::Desktop`. The tray, notifications, the single
instance, the clipboard, files dragged over the window, the colour scheme
and reduced motion are Rune's own (`crates/icebreak-rune/src/desktop.rs`,
`tray.rs`, `notify.rs`, `clipboard.rs`, `instance.rs`, `appearance.rs`). The
desktop tells the window what it hears through a `Tell`, from threads of its
own, which the window's pump hands to Rune as events; nothing polls.

- The tray (`tray.rs`): its icon, with the unread dot for a mention or an
  unread DM, and Disconnect in its menu during a call; Open Icebreak, and a
  click on it, brings the window back with the click's activation token.
  Closing the window goes to the tray when Close to tray is on and a tray
  shows the icon, and quits otherwise; with the tray gone, a closed window
  opens again. `--background` starts in the tray with a saved session, as
  starting at sign-in does, unless there's no tray to start in or the
  start brings a link to open.
- The window's focus: the core hears each time it's gained or lost, and
  that there's none while Icebreak is in the tray. The open conversation
  counts as read only with its newest message in view and the window in
  front, so what comes while Icebreak is behind stays unread.
- New messages (`notify.rs`): a sound unless it's the conversation in front;
  while Icebreak isn't in front a notification shows, as the settings allow.
  A click on the notification opens its conversation, closing Settings, and
  brings the window back.
  The launcher's badge counts the mentions and unread DMs that trigger the
  tray dot (`rune::taskbar::set_app_badge`): 1–9, or 9+ for ten or more, and
  an unread unmuted DM with no message count contributes one. On Linux,
  Icebreak also sends the same unread total through the session bus using
  Unity LauncherEntry. KDE Plasma, Ubuntu Dock and other compatible panels
  draw the count on Icebreak's launcher and hide it when it reaches zero. The
  count stays up to date while Icebreak is in the tray.
- A later start of Icebreak on the same data folder hands over to the
  running one and ends: the window comes forward with that start's token,
  and a Discord link it brought (a `LINK` on its command line, or a
  `discord://` link the desktop opened) opens once Discord is online and
  nothing is open over the window, as a link clicked in a message does
  (`links.rs`; see [Rune](rune.md)).
  Each start installs the desktop entry and keeps the link handler and
  autostart entry pointing at this executable, outside the preview.
- See-through (`see_through.rs`, `see_through` in `layout.toml`):
  Settings → Window's amount, 0 to 100%, lets that much of the desktop show
  through the window's grounds, while text, outlines and what rises over
  the window (menus, popouts, cards, dialogs, tooltips) stay solid. At 0%,
  the default, the window is made solid; above it, it's made transparent.
  It needs the GPU: where the CPU painter draws, the window stays solid.
  Clear shows the desktop as it is; Blurred and Frosted glass ask the
  desktop to blur it: on Wayland through `ext-background-effect-v1`, or
  KDE's `org_kde_kwin_blur`, and on Windows 11 through the system backdrop,
  Acrylic, Mica or Mica Alt; on X11 through KWin's blur property, which
  window managers that follow KWin honour, and the window stays solid under
  any other.
- Scrolling, the scroll bars and the middle-click autoscroll are Rune's. A
  wheel notch moves a list by Rune's `wheel_line`, which Settings' scroll
  speed sets at the next start.
- Updates (`crates/icebreak-rune-settings/src/updates.rs`, which runs with Settings closed; About shows
  it): with the check on, a look at the releases at start and every six
  hours, and Check now on About; a newer release shows in About with its
  notes, Update and restart (which downloads and checks it, its progress
  shown and Cancel offered, then ends the window so `main` finishes it),
  View release and Skip this version, and as a banner under Settings'
  sections. A look nobody asked for tells of a newer release once in a
  notification that opens About. A phone offers no Update and restart and no
  switch to install updates, only View release, and shows none of this where
  Obtainium installed the app ([Android and iOS](../packaging.md#android-and-ios)).

Its title bar is Icebreak's own, drawn across the top, where the desktop draws none (the default on Windows and on a Linux desktop not known to frame windows, such as a tiling compositor) or Appearance's "Use the system title bar" is off: Back and Forward through the conversations visited, the place (centred in the window, with the server's icon), the Inbox, and the window's buttons, which Rune draws (`view/title_bar.rs`). Alt+Left and Alt+Right go back and forward too. Appearance's "Show Discord's bar" puts Discord's bar under the desktop's title bar, or in Icebreak's own; off, the Inbox is in the conversation's header and an own frame is a slim band holding only the window's buttons. A window narrow enough for the [compact layout](rune.md#compact-layout), whose page has a Back and an Inbox of its own, has the slim band too, and nothing under the desktop's frame. The choice of frame applies from the next start; Discord's bar at once. Under it, a line runs over the conversation and the member list on the desktop.

## Display

`area/display.rs` holds the window's zoom, where it was left, and the theme
flags of this run.

- **Zoom.** Ctrl with + (or =), - or 0 steps through 50%-200% (the core's
  `zoom::LEVELS`) or back to 100%; Ctrl with the mouse wheel, or a touchpad's
  scroll, steps as well. A step shows the level in a note at the top for a
  moment. The level is Rune's `Cx::zoom`, set on every run of the view
  (`display::view` wraps the whole view for it), and zooming in stops where the
  window has no room for the layout's least size; a level kept from a larger
  screen comes down to what fits but never below 100%, once, without being
  kept, so a phone is drawn at 100%. It is kept in
  `layout.toml` as `zoom`. Rune sends a Ctrl chord as the character of the US
  key in its place, so the keys are the same on every layout. There is no
  Settings control for it.
- **Placement.** The window's size, position and whether it was maximized are
  kept in `layout.toml` as `placement` (`placement.rs`) a moment after it stops
  changing, and when the window closes; the next start puts the window back
  there, and Rune drops a position no connected display shows. A minimized
  or full screen window keeps what it had. Where Rune doesn't tell the window's
  place (Wayland), only the size is kept, from the view's size and scale.
- **Fonts.** `fonts.rs` registers DM Sans (and its italic) and Mozilla's Twemoji
  (`assets/fonts`, [attribution](../third-party/twemoji.md)) at start through
  `AppSpec::fonts`: Rune reads them in place from the binary, and with fonts
  given it doesn't load its built-in Inter. Emoji are drawn with Twemoji
  (`App::emoji_family`), so the system's emoji font is read only for an emoji
  Twemoji lacks. Each of Discord's eleven display name fonts is registered
  once, when a name in it is first on screen, so a font nobody on screen uses
  is never read; opening the name style editor registers all of them, as its
  tiles draw each name in its own (Journal takes no-break spaces). Everything
  else the fonts lack, Rune finds on the system.
- **Theme flags.** `--default-theme` starts in the default look and keeps the
  chosen theme, which Revert returns to. `--theme-dev FOLDER` shows the theme
  in `FOLDER` over the chosen one if it passes the install checks and shows it
  again each time a file in the folder (two levels down) is saved, looking
  at it twice a second; a save that fails its checks is printed and leaves the
  look as it was. Ctrl+Shift+T turns the theme off, and stops `--theme-dev`
  watching, for the rest of the run (`theme_run.rs`).

## Theme

`look.rs` turns a theme's colours into the colours the views draw with: a
built-in theme, one of the person's own (`custom_themes`), or an installed
package resolved to its colours (`icebreak_themes::theme`, see
[themes](../themes.md)). Views read them through `Look`; nothing else in the
window names a colour, but for Discord's own (the crown, blurple, role and
name colours, the nameplates' two grounds).

It's the theme `layout.toml` names, with the person's custom themes from
the same file; with none it's Bonfire. Settings' Appearance chooses
another (see [settings](settings.md)), as does the
window-control command `theme ID`: either writes `theme` into
`layout.toml`, leaving the rest as it was. A switch costs no picture:
avatars, emoji and attachments are the same buffers.
