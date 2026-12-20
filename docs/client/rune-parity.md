# Rune window parity with iced

What the iced window (`crates/icebreak-iced`) does that the Rune window
(`crates/icebreak-rune`) must do before the cutover deletes iced. The string
measure (every iced UI string used by Rune) is complete, but a feature with no
new text isn't caught by it, so this list walks the docs under `docs/client/`
and iced's module tree instead. A row is **done** (Rune does it), **partial**,
**missing**, or **impossible** (Rune has no API for it, named). Each row was
found by reading the iced module and looking for its state, its core `Action`
or its pref in the Rune crate. A row that a later commit closes changes its
status in that commit.

Rune's pinned source is the checkout of rev `158edb0`. Two of the old notes in
[rune.md](rune.md) were wrong about it: Rune **can** draw the app's own title
bar (`App::titlebar(Titlebar::new(height))`, the band marked `.window_drag()`,
the caption buttons drawn by Rune, `Cx::chrome_insets`) and **can** open more
windows (`Tx::open_shared_window`, `AppHandle::open_shared_window`).

## Rail and sidebar

| Feature | iced | Rune | Notes |
|---|---|---|---|
| Server folders: tile with a preview, open and close, nested servers, the folder's mentions and unread dot, `Action::OpenFolders`, the folder's name tooltip and menu | `rail.rs` (`Kind::Folder`, `Kind::Nested`, `Event::Folder`) | done | `rail.rs`, `crates/icebreak-rune/src/areas/nav/rail/`; Close all folders keeps what it closes |
| Unread DMs on the rail above a divider, DM home's unread dot and badge with friend requests | `rail.rs` (`Kind::Dm`, `home`) | done | `rail.rs` |
| Favorites tile | `rail.rs` (`@favorites`) | done | |
| Pill: tall while open, a dot while unread, half under the pointer | `rail.rs` | done | the tile is a `hover_group`, so its half-tall pill (`pill-pointed`) and its dot (`pill-dot`) swap on `group_opacity` with no state of ours |
| Speaker on a server with people in voice (green in a call) and the busy channels in its tooltip | `rail.rs` (`Media`, `Busy`) | partial | the speaker; not the tooltip's list of who is where |
| Server badge counts as Discord counts them (muted, unlisted, voice chats) | `rail.rs` (`marks`) | done | `rail.rs` ports iced's marks |
| Middle click marks a server or folder read | `rail.rs` (`Event::MarkRead`) | done | |
| Drag a server or folder to reorder it, or onto a folder (`Action::FileServer`) | `rail.rs` (`Drag`, `Destination`) | done | Rune's payload drag, `crates/icebreak-rune/src/areas/nav/rail/drag.rs` |
| Plain folder icons (`plain_folder_icons`) | `rail.rs` | done | read from `layout.toml`; boost goal is `crates/icebreak-rune/src/areas/nav/sidebar_top.rs` |
| Plugin buttons at the rail's foot (`ui.rail`) | `rail.rs` | done | see Plugins |
| Rail resizing by a theme, text rail, a theme's tiles, ground and foot art | `rail.rs` (`RailTiles`), `crates/icebreak-rune-kit/src/theme_art.rs` | partial | a theme's picture layers on the rail draw (`art/rail`); no rail resizing, text rail, tiles or foot art |
| Plugin column in the rail (`plugin_column`) | `plugin_column.rs` | done | `crates/icebreak-rune/src/areas/nav/plugins/column.rs`: folders (with faces), servers, lines and the plugin's tiles; its folders stay shut in the rail; clicks tell the plugin; a badge that isn't a number shows as an unread dot |
| Channel and category drag in the sidebar (`Action::MoveChannel`, the permissions question) | `arrange.rs` | done | `crates/icebreak-rune/src/areas/nav/arrange.rs`: payload drag from a row, `lists::Places`, dimmed rows, a drop line; Rune scrolls the list at its ends and cancels on Escape. Empty categories list no heading in Rune's sidebar, so they take no drop |
| A person in a voice channel dragged onto another channel (Move to) | `arrange.rs` | impossible | Rune's sidebar lists no people under a voice channel: they show on a card that takes no pointer and goes when the pointer leaves the row, so there is nothing to pick up. It would need people rows under each voice channel in the virtual list (a sidebar redesign), or a card that keeps the pointer; the Move to menu row does the same |
| Peek at a channel with Alt held (`peek_channels`, `AppState::peek`) | `peek.rs` | done | `crates/icebreak-rune/src/areas/nav/peek.rs`: `App::on_modifiers` hears Alt alone, a sidebar row's hover and first pointer move say which row and where, and the core's `Action::Peek` is asked 120 ms after the pointer settles; the cards sit beside the sidebar and take no clicks |
| Tree sidebar of a theme | `sidebar/tree.rs` | missing | needs a tree model of the sidebar that Rune's list rows do not have yet |
| Channel list: categories, unread marks, pinned, voice, boosts, DM filter | `sidebar/*` | done | `crates/icebreak-rune/src/areas/server_admin/area/server_admin.rs`, `sidebar_rows.rs` |

## The window's own frame

| Feature | iced | Rune | Notes |
|---|---|---|---|
| Icebreak's title bar: Back and Forward, Inbox, Help, minimize, maximize, close, a drag to move, a double click to maximize | `window_bar.rs`, `frame.rs` | done | `titlebar.rs` (policy), `view/title_bar.rs` (band), `App::titlebar(.own_frame(true))` at start; Rune draws the caption buttons, move and maximize by `.window_drag()`. Rune draws the resize edges too. The arrows and tools are text faces with a help string, not iced's glyphs and tips |
| Title bar setting (`system_title_bar`, `discord_bar`), applying from the next start | `frame.rs` | done | the frame at the next start, `discord_bar` at once (`Cx::titlebar_height`); the Inbox and Help move between the bar and the header |
| Window zoom (Ctrl+`=`, Ctrl+`-`, Ctrl+0) | `shell.rs` | missing | |
| A call tile popped out (Pop Out Stream, Video, User) with Stay On Top and Return | `call/popout.rs` | done | `crates/icebreak-rune/src/areas/calls/call/popout_window.rs`: `Tx::open_shared_window` with a `SharedWindowSpec` whose view fn reads the same `Window` (the host shares the state itself, so `Window` needed no change); the window's key says which tile it shows, Stay On Top is `WindowHandle::set_always_on_top`, `on_close` returns the tile, and the call ending closes it. Not seen in a headless test (no secondary windows there): the state and the key are tested, the window by `scripts/ui-session` |
| Several Icebreak windows (`multiple_windows`) | `instance.rs` | done | Rune's `single_instance` skip |
| Placement kept across starts | `shell.rs` | impossible | Rune restores a frame on macOS only (`remember_frame`) |
| Flash the taskbar on Windows (`flash_taskbar`) | `shell.rs` | done | `native.rs`: `WindowHandle::flash`, which Rune does with `FlashWindowEx`, on a message that arrives while Icebreak isn't focused (not a call), stopped when the window is focused again. The handle comes from `App::on_window`, not a `Tx` call. Written for Windows and checked only as types: no Windows machine here |
| GPU-failure banner | `graphics.rs` | impossible | Rune opens on the CPU painter and hands over, with no failure to report |
| Blur behind a see-through window on X11 | `src/blur.rs` | done | `native/x11_blur.rs`: `x11rb` sets `_KDE_NET_WM_BLUR_BEHIND_REGION` on the window id from `WindowHandle::with_raw_handle`, when the window is made and when Appearance's look changes. Tested against Xvfb; on KWin's X11 session only, which isn't here |
| Closing into the tray, tray menu, notifications, sounds, single instance, links, autostart, updates, away | `shell.rs`, `desktop.rs` | done | see [rune.md](rune.md) |

## Keyboard

| Feature | iced | Rune | Notes |
|---|---|---|---|
| The keymap file's shortcuts: Help, Mute, Deafen, Pins, Inbox, Mark top inbox, Members, Emoji, Stickers, Upload, Copy link, Join server, Current call, Answer, Start call, Previous and Next server | `shortcuts.rs` | done | `shortcuts.rs`, heard before the focus does; a custom keybind on the same chord takes priority |
| Page Up and Down scroll the list opened last by 0.9 of its height, Shift+Page Up to the first unread, Shift+Page Down | `paging.rs` | partial | Rune's own Page Up and Down scroll the nearest list; Shift+Page Up jumps to the first unread; Escape's last step isn't ported |
| The keyboard through the messages (Alt+Up from the composer, arrows, Home/End, letter keys) | `timeline/keys.rs` | done | `crates/icebreak-rune/src/areas/timeline/message_keys.rs`: the composer's `on_input_key` takes Alt+Up (and blurs); while a message is stepped on the window's `on_key` gets the arrows, Page keys (a list's visible rows), Home, End, Enter, the Menu key, Shift+F10, Alt+Enter, Escape and the menu's own letters (`message_key_act`), and `scroll_into_view_in("timeline", item)` shows the row; the row is lit with its `⋯` bar and a 3 px edge, and a press outside the timeline (`on_any_press`) takes the keys back |
| A configured keybind has priority over the built-in with the same chord | `shortcuts.rs` (`custom_owns`) | done | `crates/icebreak-rune/src/areas/settings/keybinds_heard.rs`'s `custom_owns`, as iced's: only once the desktop runs the keybind (not while it is still being asked), by scan code and modifiers |
| An unidentified key in a keybind, mouse buttons in a keybind | `keybinds.rs` | impossible | Rune hears identified keys, and no mouse button, in its key hooks |

## Messages, people and settings the window reads

| Feature | iced | Rune | Notes |
|---|---|---|---|
| Messages, groups, replies, reactions, attachments, embeds, polls, components, forwards, threads, forums, editing in the row, text selection | `message/*`, `timeline/*`, `edit.rs` | done | |
| Long messages folded (`collapse_long`) | `message/mod.rs` | done | `crates/icebreak-rune/src/areas/timeline/fold.rs` |
| Compact display's avatars (`display_compact_avatars`) | `message/compact.rs` | done | `crates/icebreak-rune/src/areas/timeline/timeline.rs`'s `author_face`, at the text's size before the name; Rune's Compact is the name line and the text, with no time column, as before |
| Reaction counts as digits (`reaction_digits`) | `menus.rs` | done | `crates/icebreak-rune/src/areas/timeline/message_quick.rs`: the message menu's four quick reactions (the account's frecency, `frequent_reactions_in`), numbered in their corners with the setting, and 1 to 4 react from the menu |
| Seconds on the clock (`clock_seconds`), the 12 or 24 hour clock (Auto reads the system's), and the times moving on as they turn | `timeline/clocks.rs`, `crates/icebreak-rune-kit/src/system_clock.rs` | done | message times follow the clock and seconds (`crates/icebreak-rune-kit/src/times.rs`, `crates/icebreak-rune-kit/src/system_clock.rs` ported as it was); while a timeline shows, ONE wake to the next local midnight (`Window::sync_day`) rebuilds it, so "Yesterday at" and the dates move on; a message's time reads the minute only through its day, and the call, poll and activity clocks keep their own timers |
| Picture viewer's Zoom In and Out, drag, wheel, click to zoom about a point | `media_zoom.rs`, `image_viewer.rs` | done | `crates/icebreak-rune/src/areas/timeline/viewer_zoom.rs`: the bar's toggle, a click about the point (a click without a drag fits it back), a drag or the wheel while zoomed, held over the room, fitted again on stepping; `El::scale` and `El::offset` in a clipped room, which Rune springs and lands at once under Reduce Motion |
| Which pictures animate: GIFs, stickers, emoji, other (`animate_*`) | `pictures.rs`, `playback.rs` | done | `pictures::Kind`: attachments are GIFs (stickers when placed as one), custom emoji and the emoji picker are emoji, the sticker picker stickers, the GIF picker GIFs, the rest other; `set_playing` reads the four flags once per prefs change, and a held kind keeps its first frame and starts no decoder |
| Boost gems on members (`boost_gems`) | `members.rs` | done | a gem after the name, with "Server boosting since" as its tip; without the setting, no gem and no tip |
| Cosmetics of others: decorations, nameplates, profile effects, frames, backgrounds, name styles, server tags, connections (`profile_effects`, …) | `looks.rs`, `profile/cosmetic.rs`, `members.rs` | partial | Rune draws badges and name colours |
| Streamer mode's cover (names, tags, links hidden), the pill on the account card, the toast | `privacy.rs`, `privacy_notice.rs` | partial | Rune silences sounds and notifications only |
| The DM search in the switcher (`dm_search_switcher`) | `switcher.rs` | done | `crates/icebreak-rune/src/areas/nav/sidebar_top.rs`'s `search`: with the setting, the DM list's top is Discord's Find or start a conversation button (opening the quick switcher) in place of the filter field, and the list isn't filtered |
| Search history kept across starts (`layout.toml`'s `search_history`) | `search.rs` | done | read at the first frame, written when a search adds to it |
| Search's From filter and member search | `search_filters.rs` | done | iced's From filter suggests from the same `mention_candidates` Rune uses; there is no other member search |
| Drag and drop of files onto the window, the aside's composer and a new thread; the hover highlight | `uploads.rs`, `drop.rs` | done | Rune's `on_drop_files`, `on_drop_hover` |
| Search popout, Filters dialog | `search_popout.rs`, `search_filters.rs` | done | |
| Peeking at channels (`peek_channels`) | `peek.rs` | done | as above |
| Submenus beside or sliding (`submenus_beside`, `submenus_slide`) | `menus.rs` | done | `menu/fold.rs`: with `submenus_beside` off a row's submenu folds down under it, indented 12, a press toggling it and hover not opening it; `submenus_slide` glides the height with `fold_glide` |
| Theme packages: art, fonts, sounds, motion, chrome, text effects, transitions, readable text, text glow (`crates/icebreak-rune-kit/src/theme_art.rs`, `theme_chrome.rs`, `theme_effects.rs`, `theme_transition.rs`) | `theme*.rs` | partial | colours, window look and static picture layers on the rail, sidebar, chat, members and header (`crates/icebreak-rune-kit/src/theme_art.rs`); not drawn: tile, textures, blur/blend, drift, sprite frames, overlays, glass (need Rune shader and backdrop-blur APIs), text looks and glow, transitions, particles, events, foil, sounds, chrome words |
| Notification's click when Icebreak isn't running | `notify.rs` | partial | Windows: done as written, with `Identity::activation("icebreak")`: a toast opens `icebreak://notification/<id>?room=…`, which starts Icebreak or reaches the running one, and `notify::room_of_link` reads the conversation from it (unit-tested; no Windows machine here). Linux: impossible, as a notification server hands a click back only to the process that posted it, so the desktop entry hint raises an Icebreak that runs, and cannot carry the room to one that doesn't |
| The tray menu's Open focusing a Wayland window | `tray.rs` | impossible | Rune hands an xdg-activation token only with the icon's click (`TrayEvent::Activate`); `TrayEvent::Menu(String)` carries none and its dbusmenu never reads the token the host provides. The app can't make a token itself: one needs the serial of an input event on its own surface, and a window closed into the tray has none. Needs Rune to put the token in `TrayEvent::Menu` |
| Font smoothing's restart note | `settings/font.rs` | impossible | Rune switches smoothing live |
| Linux idle on sway, Hyprland, COSMIC and X11 | `idle.rs` | partial | the root crate's helper stays |

## Plugins

| Feature | iced | Rune | Notes |
|---|---|---|---|
| Slots: banner, composer, call actions, voice panel, profile, message, sidebar banner, account, settings page, dialog | `plugin_slots.rs` | done | `crates/icebreak-rune/src/areas/plugins_ui/slots.rs` |
| Tree widgets | `plugin_tree.rs` | partial | `crates/icebreak-rune/src/areas/plugins_ui/tree.rs` draws the common ones |
| Settings → Plugins, consent, sign-in, safe mode, toasts, web-named keys, overlay | `plugin_*.rs`, `settings/pages/plugins*` | done | |
| Manifest `ui`: hidden parts (`Part`) | `plugins_ui.rs` | partial | `crates/icebreak-rune/src/areas/plugins_ui/look.rs` derives `UiOverrides` when the core says the plugins changed (`Effect::Interface`, which the window ignored until now, so no real plugin's name reached the slots either) and hides the rail, channel list, header, account panel, member list, account identity, typing line, welcome, the composer's +, GIF, sticker and emoji buttons, and a message's Reply, React and More. Not drawn: the sidebar banner (Rune draws none), replaced parts |
| Manifest `ui`: colours and sizes | `plugins_ui.rs` (`dressed`, `keep_sizes`) | done | `crates/icebreak-rune/src/areas/plugins_ui/look/dress.rs`: the 17 colours Rune's `Look` has (a token it has no field for is accepted, not drawn), kept readable, off on the screens no plugin may restyle; the six sizes are read where the views lay out |
| Manifest `ui`: rows added to menus, rows relabelled, hidden or moved | `plugins_ui.rs`, `menus.rs`, `place_menus.rs`, `person_menu.rs` | done | place menus, a person's, a message's (and a voice message's), the composer's field menu, the attach tools, a picture's and sticker's, a reaction's emoji, a profile's role: `crates/icebreak-rune/src/areas/plugins_ui/look/surfaces.rs`. Not drawn: an emoji in a message's text (Rune gives an inline image no right click of its own), a profile's overflow (Rune has no such menu) |
| Manifest `ui`: buttons in the rail and in a conversation's header | `rail.rs`, `header.rs` | done | a tile of the label's first letter or its kit icon, and a text or icon button; `crates/icebreak-rune/src/areas/plugins_ui/kit_icons.rs` draws every `ui::ICONS` name, in rows and widget cells too |
| Pane tabs (`plugin_tabs`) | `plugin_tabs.rs` | done | `crates/icebreak-rune/src/areas/plugins_ui/tabs.rs`: top or bottom strip, bookmarks, add, X and middle click, number badges, drag reorder, a right click's `tab` rows; a tab picture not on Discord's CDN shows the room's face (Rune has no fetch for a plugin's web pictures) |
| Folding panes by a plugin (`ui.fold_panes`) | `pane_fold.rs` | done | `crates/icebreak-rune/src/areas/nav/plugins/fold.rs`, `crates/icebreak-rune/src/areas/nav/plugins/sliver.rs`: slivers, hover delays, over the chat or in the room, pin, `pane_fold`; the sliver doesn't follow the list's scroll, a voice channel's people show as a dot, not faces, and the rail doesn't hold a pane open as it did |
| Row drag onto the conversation's right half (a plugin's `row_drags`) | `row_drag.rs` | done | `crates/icebreak-rune/src/areas/plugins_ui/row_drag.rs`: Rune's payload drag from a sidebar row, a drop zone over the right half, `row_drop`; the answer opens in the right panel |
