# The tray

Closing the window leaves Yapfast running in the system tray: the session, a call, notifications, ringing and sounds go on. The
tray icon is Yapfast's logo in Yap's marigold, with a red dot cut into its
corner while a mention or a DM waits unread, as Discord counts them. Clicking
it opens the window. Its menu has Open Yapfast, Disconnect during a call,
Check for updates, Restart Yapfast and Quit; Discord's has Open Discord,
Check for Updates and Quit Discord. Check for updates runs the same
one-time check as Check now in Settings → About, and tells of a newer
release in a notification, as the six-hourly check does: once for each
release, and not one that was skipped. Restart Yapfast does what Settings →
Advanced's button does: it leaves any call and opens a new Yapfast window
with the saved settings.

Settings → Window uses the application icon's choice in the tray by
default. Turn off “Use the application icon in the tray” to choose a
separate icon while Yapfast runs. A custom image keeps the unread dot in
its lower-right corner. A separate choice is kept as `tray_icon` in
`layout.json`, with an imported image saved as `tray-icon.png` beside it.

Settings → Window has "Close to tray", on unless turned off
(`close_to_tray` in `layout.json`). Off, or with no tray to show the icon,
closing the window quits Yapfast; the setting's description
says when there's no tray. A tray that starts after Yapfast, or comes back,
still gets the icon.

## Starting again

Starting Yapfast while it runs on the same data folder brings the running
one's window forward, making it again if it was closed to the tray, and the
new start ends (`crates/yapfast-rune/src/instance.rs`). A start can carry one link (see
[Links from other apps](#links-from-other-apps)), which the running Yapfast
opens. A start with `--background`, as at sign-in, just ends. Settings → Window → "Allow multiple windows"
(`multiple_windows` in `layout.json`, off unless turned on) starts another
Yapfast instead, with its own window and tray icon. Each folder is its own:
another `--data-dir` always starts. The preview never asks.

The name a data folder's Yapfast claims is the app id for the usual folder
and the id with a hash of the folder for another, so each folder is its
own. On Linux the first start binds `$XDG_RUNTIME_DIR/rune-instance-<id>.sock`
and serves `org.freedesktop.Application` on the session bus; a later start
sends its arguments and the activation token the desktop launched it with
(`XDG_ACTIVATION_TOKEN` on Wayland, `DESKTOP_STARTUP_ID` on X11) and ends,
and the token goes to the window that opens or comes forward. On Windows
the first start listens on a named pipe and lets the later one take the
foreground. Before Yapfast starts itself again (Restart, an update) it
releases the folder, so the next start claims it at once.

## Links from other apps

The desktop hands Yapfast a link after `--open-link`: Windows runs
`"…\yapfast.exe" --open-link "%1"`, and the desktop entry
`yapfast --open-link %u`. Windows puts the link into that command line as it
comes, quotes included, so one link can split into several arguments. Nothing
after `--open-link` is read as an option, and when more than one argument
follows it, Yapfast starts, or shows the running one's window, without the
link (`src/main.rs`). A link given on its own, as in
`yapfast https://discord.com/channels/…`, opens too. Every argument under
`discord:` or `yapfast:` counts as a link; one naming no place Yapfast has,
such as Discord's library or settings, only starts Yapfast or shows its
window, as every link does in a Matrix-only build. The link passes on as the
URL standard writes it, a space percent-encoded, so it stays one word on the
socket. Yapfast opens the place once Discord is online, and a first start
waits for its snapshot in the same way. A link that comes while a dialog is
open waits until it closes, so a link from another app or a web page never
swaps what an Authorize, Redeem or Join click is for. The restart a changed renderer setting
makes doesn't open it again.

Settings → Advanced → "Open Discord links in Yapfast" claims `discord://`
for this Yapfast, and its own `yapfast://` with it; turning it off gives each
back as it was (`crates/yapfast-rune/src/desktop/scheme.rs`, on Rune's
`AppHandle::claim_url_scheme` and `restore_url_scheme`). Showing the switch
asks Rune, which reads a file or the registry and starts no process. Rune
returns an opaque token for what was there before; the tokens wait in
`url-scheme-previous` in the data folder, and turning the switch off, or
`yapfast.exe --release-discord-links`, hands them back, so each scheme goes
back to the app that had it. Where Rune has no token, the claim is just taken
off.

- **Windows**: the switch is the current user's
  `Software\Classes\discord` command. The installer registers only
  `yapfast://`; uninstalling runs `yapfast.exe --release-discord-links`
  (`crates/yapfast-rune/src/desktop/release.rs`, which restores from the data
  folder without opening a window), which gives `discord://` back.
- **Linux**: the switch is the person's own `mimeapps.list`: it's on while
  its `[Default Applications]` name Yapfast's entry for
  `x-scheme-handler/discord`, and turning it off puts back what was there.
  Yapfast's desktop entry declares only `x-scheme-handler/yapfast`. gio and
  xdg-open follow a default to an entry that doesn't declare the scheme, so
  the claim works, and without a Discord app installed the desktop doesn't
  fall back to Yapfast for Discord's links.

A claim an older, iced-window build made kept its own backup (the registry
key `Software\Yapfast\DiscordProtocol`, or `discord-protocol-previous` in the
data folder); this build no longer reads them, so releasing such a claim takes
Yapfast's handler off without naming a successor.

## Starting at sign-in

Settings → Window has Discord's two switches: "Automatically open Yapfast
when your computer starts up" starts Yapfast when the person signs in to their
computer (`crates/yapfast-rune/src/autostart.rs`, on Rune's `rune::login_item`), and "Start Yapfast minimized", greyed out while
the first is off, adds `--background`. The entry is the setting, not
`layout.json`: on Windows a value named
`Yapfast` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, on Linux
`io.github.yapfast.Yapfast.desktop` in `$XDG_CONFIG_HOME/autostart`. Each
window reads it, so turning Yapfast off in Task Manager's Startup apps (an odd
first byte in `Explorer\StartupApproved\Run`), or a desktop setting
`Hidden=true` or deleting the file, shows as off. Turning it on here clears
Task Manager's record too. Each start, outside the preview, rewrites an entry
that's on with this Yapfast's path (`Window::refresh_autostart`), so moving its folder or an update keeps it
working. The entry keeps `--data-dir` if Yapfast had one; an AppImage's entry
names the AppImage, not its temporary mount. The preview, and platforms
without either, don't show the switches. Whether the entry has `--background`
is the minimized switch; `layout.json`'s `start_minimized` keeps it for while
the entry is off (as Discord keeps `START_MINIMIZED`), taken from the entry
each time Settings reads one that's on, so one Task Manager turned off comes
back as it was. The Windows installer's "Start Yapfast
automatically when Windows starts" writes the same value, and uninstalling removes it.

`--background` restores the saved session and goes to the tray without
showing the window, or shows it when there's no session to restore, since
signing in needs it, and when the start brings a link to open. Windows knows at once whether the icon went into the
notification area; without it the window shows. On Linux the bus says a
moment later, and a tray that's missing, or goes while the window is closed,
opens the window. A GPU that can't start leaves Rune on its CPU painter
([renderers](client/window.md#building-and-running)).

## The window

`crates/yapfast-rune/src/desktop.rs` holds the window's desktop. Yapfast
lives without a window (Rune's `App::keep_running`). Closing the window
drops it and every picture and icon made to draw, rather than hiding it.
What only the window used stops with it: Settings close as their own button
closes them, with the microphone meters and the camera test that Voice
settings run; an open menu, the picker and a card go; the call's popup goes
with the microphone its level reads, and the call's cameras make no frames
until the window is back. Half a second later Yapfast gives freed memory
back (`release_memory` in `src/desktop.rs`):
`malloc_trim` on Linux; on Windows `HeapCompact` on the process heap, which
Rust allocates from, and `SetProcessWorkingSetSize(-1, -1)`, which empties
the working set. Task Manager's Memory column is the private working set,
which the window's pages would otherwise stay in; they come back from the
standby list if touched.

Closing to the tray also drops the shared cache of decoded Discord
previews and dismisses an open profile card. 
The core's state stays, and so does each area's own (the rail, the sidebar,
the timeline, the composer), so a new window shows them without asking the
core again.

Opening makes the window again on the same conversation, and everything
else from the application's state. Yapfast runs until quit, so Quit, the
renderer restart and closing without a tray end it.

Without a window, backend events still apply. After each burst Yapfast rings for
an incoming DM call, or stops, and updates the tray icon. A notification
clicked while the window is closed opens it on that conversation.

## Linux

The icon is a StatusNotifierItem with its dbusmenu (`rune::Tray`,
`crates/yapfast-rune/src/tray.rs`). Yapfast counts the tray as there while
the StatusNotifierWatcher is.

KDE Plasma, and most bars such as Waybar, run a watcher. GNOME needs the
AppIndicator extension; without it closing quits.

On Wayland a window comes to the front only with an xdg-activation token
from input the compositor saw. KDE Plasma sends one just before a click on the
icon, and Yapfast raises the window with it, as it does with a later start's
token. A menu pick has no token, so Open Yapfast from the menu can't focus a
Wayland window, though clicking the icon can.

## Windows

The icon is `Shell_NotifyIcon`, on a thread of its own (`rune::Tray`). A left
click opens Yapfast and a right click shows the menu. Yapfast releases the
folder before starting its replacement. If the notification area won't take
the icon, closing quits.

The bar is a cross-build and Wine (`scripts/build-windows`, see
[the Windows beta](windows-beta.md)). On real Windows, check:

- the icon is crisp at 100%, 125%, 150% and 200% scaling, and its dot shows
  for an unread DM or a mention;
- a left click opens the window, at its size and place, on the same
  conversation, and a right click shows the tray menu without a column for
  check marks. Clicking elsewhere dismisses it;
- Check for updates starts a check while the window stays closed, and a
  newer release shows a notification; Restart Yapfast in the menu and in
  Settings → Advanced each open a new window;
- a call keeps going with the window closed, and Disconnect ends it;
- Task Manager's Memory column drops when the window closes, and stays down
  for a minute;
- after restarting Explorer, the icon comes back;
- the icon goes when Yapfast quits, and doesn't linger until hovered;
- with "Start when you sign in" on, signing out and in starts Yapfast in the
  tray with no window, and Task Manager's Startup apps lists it; turning it
  off there shows as off in Settings;
- the installer's "Start Yapfast automatically when Windows starts" does the same, an update
  installs over a running Yapfast, and uninstalling leaves nothing in Startup
  apps.

The registry side is checked under Wine: `autostart::windows::tests`, ignored
since it writes the current user's Run key, passes with a throwaway
`WINEPREFIX`, and the installer installs, updates over Task Manager's "off",
and uninstalls under `xvfb-run` in one, leaving the data folder.

## Testing

`scripts/ui-session start --tray` runs `testing/tray_host.rs`, a minimal
StatusNotifierWatcher, on the session's private bus. It refuses to run
outside the isolated display, where it would stand in for the desktop's tray.
`do 'tray menu'`, `'tray click Disconnect'`, `'tray activate'` and
`'tray icon NAME'` act as a tray would, `'tray off'` and `'tray on'` take the
tray away and bring it back, and `'window close'` closes the window as its
close button does. `testing/measure_tray.py` measures memory through these.
