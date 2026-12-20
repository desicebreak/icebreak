# Keybinds

Keys held together that do something in any app, as Discord's keybinds:
push to talk, push to mute, toggling mute, deafen and the input mode. They
work in Discord and Matrix calls alike.

## Built-in window shortcuts

Ctrl+/ opens Settings → Keybinds, which also lists the built-in shortcuts
(Discord's Ctrl+/ shows the same list in a dialog of its own).
The window embeds [the default keymap](../assets/keybinds/default.json)
for its shortcut matches and for the list on that page. Widget-specific
shortcuts are handled by their widgets and appear in the same list.
The list keeps the groups, order and words of Discord's own list (its
`TOGGLE_HOTKEYS`) for the shortcuts the app has. Ctrl+/ and Ctrl+' also
match with Shift, as Discord binds them, for layouts that need Shift to type
the character.
They work while the window is focused, require the exact modifiers, ignore
key repeat, and rest while recording a keybind. Custom watched keybinds take
priority when they use the same keys, so a toggle runs only once. Chat
shortcuts wait while a dialog or settings takes the keys; mute and deafen
still work there, just like the account buttons.

| Action | Shortcut |
| --- | --- |
| Toggle mute / deafen | Ctrl+Shift+M / Ctrl+Shift+D |
| Toggle pins / inbox | Ctrl+P / Ctrl+I |
| Mark the inbox's top unread channel read | Ctrl+Shift+E |
| Toggle members or a voice channel's chat | Ctrl+U |
| Toggle emoji / stickers | Ctrl+E / Ctrl+S |
| Upload a file | Ctrl+Shift+U |
| Copy channel link | Ctrl+Shift+L |
| Previous / next server (including DM home) | Ctrl+Alt+Up / Down |
| Create or join a server | Ctrl+Shift+N |
| Go to current call | Ctrl+Alt+Shift+V |
| Answer incoming call | Ctrl+Enter |
| Start a DM or group call | Ctrl+' |

Each action uses its existing UI handler and is offered only where its
button is available. Out of a call, mute and deafen change how the next
call starts. Letter shortcuts follow the active Latin layout, or the
physical letter key with a non-Latin layout.

The list also includes the existing quick switcher (Ctrl+K), search
(Ctrl+F and Ctrl+Shift+F), history (Alt+Left/Right), GIF picker
(Ctrl+G in the composer), typing to focus the composer, and message
navigation. Alt+Up in the composer still enters the messages; P pins or
unpins the focused message when permitted. Channel navigation, keyboard
drag and drop, and speech shortcuts are not provided by these bindings.

## In settings

Settings → Keybinds lists them in its Custom keybinds card, as Discord's page
does. Each row has an action dropdown, its keys with an inline Record
button (Stop while recording), delete and an enable switch, and Discord's
words for what the action does under them. Add a Keybind, at the card's
title, adds an enabled row doing nothing (Unassigned) with no keys, as
Discord's does. Disabling a row preserves its action and keys,
but stops watching it; `enabled` is kept with the binding in `layout.json`,
and older bindings without the field remain enabled.
The actions offered are Discord's Push to Talk
(Normal), Push to Mute, Toggle Mute, Toggle Deafen and Toggle VAD (push to
talk or voice activity). Push to Talk does something only in push to talk,
as in Discord, and is watched only then.

Settings → Voice & video records the push-to-talk keybind, as Discord's page
does: it's watched beside the page's (see
[Discord's microphone](discord/voice.md#push-to-talk) for what push to talk
sends).

Recording takes the keys pressed together, up to four, and ends once they're
all up again; Escape, pressed first, stops without changing anything.
While anything records, keybinds don't fire, so pressing a toggle's keys to
record them doesn't toggle it; ones held already go on until their keys come
up. `crates/icebreak-rune/src/view/settings/keybinds.rs` has the page, and
`crates/icebreak-rune/src/keybinds/` records the keys with the core's
`Recorder` (`icebreak_core::keybinds`) and starts the watcher, which is the
root crate's (`src/keybinds/`; [rune.md](client/rune.md)). Recording takes
keys only: no mouse buttons, though a bound Mouse 4 or 5 is heard.

A plugin with the `keybinds` capability adds its own actions to the list,
each as *Plugin name: label* after Discord's ([its manifest](plugins/manifest.md#keybinds-and-sounds)).
Choosing one and recording keys binds them; keys another keybind or push to
talk already uses are refused, with a note saying so, so a plugin never takes a
key Icebreak uses. A press tells the plugin that its action ran and nothing
about the keys; a binding whose plugin is off or gone does nothing and says so.
Keys a manifest suggests (`keybinds[].default`) are bound once, when the plugin
is first on, as a keybind of the page's own; `plugin_keybind_defaults` in
`layout.json` lists the actions offered so, so one removed isn't bound again,
and suggested keys another keybind has are skipped.

## Kept in layout.json

A key is kept by its scan code, as Rune gives it (evdev's on Linux, set 1's on
Windows, the virtual key codes on macOS), so it's the same key on any keyboard
layout, with its name and, for the portal below, its keysym. Mouse 4 and 5
have reserved values in the same field, the same on every system. The keys of a keybind are kept as
its last key, with the others before it in `with`:

```json
"push_to_talk_key": { "scancode": 50, "name": "M", "trigger": "m",
                      "with": [{ "scancode": 29, "name": "Left Ctrl", "trigger": "Control_L" }] },
"keybinds": [{ "id": 1, "action": "toggle_deafen", "keys": { "scancode": 32, "name": "D" } },
             { "id": 2, "action": "plugin", "plugin": { "plugin": "com.example.controls", "action": "next" },
               "keys": { "scancode": 49, "name": "N" } }]
```

A single key is kept as before keybinds had more, and a build from then
reads a combination as its last key: `layout.json` that fails to read loses
every setting, so nothing here may fail on an older or newer file. An action
from a later build reads as Unassigned. Each keybind's `id` names its shortcut
for the portal (`keybind-<id>`), so the desktop keeps what it allowed when
others are removed; the Voice page's is `push-to-talk`, as before.

## Matching keys

What a keybind is (its keys, its action, what `layout.json` keeps, the
recorder and the notes on where keybinds work) is the core's
(`icebreak_core::keybinds`), which both clients read. `src/keybinds/matcher.rs`
turns key events into keybinds on whichever thread hears
them, looking through the few keys bound; it allocates only when the
keybinds change. It is plain state with no system behind it, which its tests
run on: holds, repeats, combinations, the modifiers' two sides, which toggle
gives way, two holders, and keys let go.

- A keybind fires when its last key goes down with the others held. Other
  keys held as well don't stop it, so push to talk works while moving in a
  game. A key going down again before coming up is a repeat and changes
  nothing, so a toggle happens once a press.
- In a combination, Ctrl, Shift, Alt and Super hold on either side, and
  settings name them without one ("Ctrl + Shift + M"); a modifier alone is
  the side recorded ("Right Ctrl").
- Among the keybinds one key completes, a toggling one gives way to one that
  holds all its keys and more, so Ctrl+Shift+D doesn't also fire Ctrl+D, as
  Discord's do. Holding ones always hold.
- Two push-to-talk keybinds hold until both are up.
- Losing the keys, as when the window loses the focus or the X server goes,
  lets everything go.

Push to talk and push to mute set `icebreak_core::push_to_talk`'s atomics
from that thread, so the microphone never waits on the window. Toggles go to
the window's event loop and run as its mute and deafen buttons do, sounds
included; Toggle VAD changes the Voice page's input mode.

## Hearing keys in other apps

The root crate's `src/keybinds/` gets the events from crates and feeds them to
the one matcher; none of it is hand-rolled FFI but the X11 reading and a
Windows workaround.

| Desktop | Crate | How | Hears | Checked |
| --- | --- | --- | --- | --- |
| Wayland | `ashpd` | The xdg-desktop-portal GlobalShortcuts portal: one session binds a shortcut for each keybind, described by its action and offering its keys as the preferred trigger in the shortcuts specification's words (`CTRL+SHIFT+m`), and runs it from Activated to Deactivated. The desktop matches the keys, may ask to allow each shortcut or give it others, and the page says what it gave each. KDE Plasma, Hyprland and GNOME from 48 have the portal | What the desktop lets a shortcut be | Against a stand-in portal on a private bus (`the_portal_binds_the_keybinds_and_runs_them`); not on a real desktop |
| X11 | `x11rb` | XInput 2's raw key and button events on the root window, which come whatever window has the focus and leave the keys to it. The keys' mask is selected only when a keybind uses a key, the buttons' only when one uses a mouse button | Every key, Mouse 4 and 5 (buttons 8 and 9) | Under Xvfb, with xdotool typing and clicking (`x11_hears_the_keys_whatever_has_the_focus`) |
| Windows | `handy-keys` | Its low-level keyboard hook, and mouse hook for the side buttons, on a thread of their own; they see releases, unlike `RegisterHotKey`, and pass every event on | Keys the crate names, Mouse 4 and 5 | Type-checked for `x86_64-pc-windows-msvc`; key mapping in unit tests; not run on Windows |
| macOS | `handy-keys` | Its event tap, which needs Accessibility to be allowed to Icebreak in System Settings, under Privacy & Security; the page says so when it isn't | Keys the crate names, Mouse 4 and 5 | Type-checked for `x86_64-apple-darwin`; key mapping in unit tests; not run on macOS |

Rune's own global shortcuts weren't used: they hold a modifier and one key,
grab the key from other apps on X11 and Windows, take no mouse buttons, and
call the window's thread, where the microphone would wait on the window.

`handy-keys` on Windows and macOS gives a key as a name of its own, which
`src/keybinds/keys.rs` turns into the key Rune would, and so into the scan
code the window recorded (set 1's on Windows, the virtual key code on macOS).
Keys that crate has no name for aren't heard there; X11 hears every key by
its code, as evdev's plus 8. On Windows, Pause's release comes with its press.
The crate puts its hooks back if the system drops them and reads the
modifiers it holds, so a Shift let go while a hook was away doesn't stay held;
the matcher lets go of a modifier the crate no longer reports held.

If the hooks stop, the keys are let go, the page says "Icebreak lost the keys
of other apps", and the window's own keys stand in.

The hooks heard nothing while Icebreak's own window had the focus, in every
release up to 0.4.1 (issue #249): keybinds worked with another app in front
and stopped as Icebreak came to the front. The window registers the process for
raw keyboard and mouse input as its event loop starts, for device events
Icebreak never reads, and Windows calls no low-level hook of a process
registered so while one of its windows has the focus. So the hook's start
removes that registration (`RIDEV_REMOVE`, in `src/keybinds/raw_input.rs`),
and logs it. This comes from other programs' reports of the same symptom, not
from a run on real Windows, and the window's own keys no longer stand in on the
hook's thread, as they once did.

Where none of these works, as on a wlroots desktop such as Sway, which has no
GlobalShortcuts, the window's own key events stand in (`window_key`), so
keybinds work while Icebreak is in front, and settings say so, as Discord's
browser client does. The watcher runs while any keybind is set, in calls or
not, and with the window closed to the tray: a thread blocked on the X server
or on the hooks' events, or the portal's task on the network runtime. Changing
a keybind starts it again, which on Wayland is a new portal session.
