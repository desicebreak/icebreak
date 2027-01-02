# Menus in the Rune window

A right click opens a menu at the pointer (`crates/icebreak-rune-people/src/menu/`). `crates/icebreak-rune-people/src/area/menus.rs`
keeps the open one (`Ui::menu`), draws it over the window with a backdrop
that closes it, and closes it on Escape.

- A menu opens beside the pointer, whole: near the window's foot it slides
  up, and only one taller than the window scrolls. One with `above` opens
  above that control instead, as Stream Settings does ([calls](calls.md)).
- A person's, a place's or an activity's menu is as wide as its longest row
  needs, from 198 to 320 px, so a longer language isn't cut short.
- Rows are lettered at 13 px with grey icons, except a destructive row's,
  and light up under the pointer.
- A row has its label, an optional subtitle, a tick (a level in force, or a
  checkbox for a switch, or a radio for one of a group), a line above it (`separated`) and a submenu that
  opens beside it (unless folded, below), on hover or a press. Pointing at
  another row closes it, or opens that row's in its place, after 0.15 s, so
  the way to the submenu can cross other rows; once the pointer is on it, it
  stays (`submenu.rs` of `icebreak-rune-kit`, which the account card's Switch
  Accounts and the share menu use too). A row with `click` does that on a
  press instead of opening its submenu: Mute server mutes until it's turned
  back on, the times being its submenu.
  Appearance's Submenus chooses where a submenu opens: beside the menu
  (`submenus_beside`, the default), or folded down under its row, indented
  (`fold.rs`; a press opens and closes it, and `submenus_slide` glides the
  fold).
- `place.rs` builds the menu of a place from the core's `menu_choices`,
  `header_choices` and `thread_more_choices`: a server's, a channel's, a
  category's, a folder's, a thread's or a DM's, in Discord's wording
  (`labels.rs`), with Copy ID only under Developer Mode. Right-click a
  server on the rail, a room in the sidebar, or the sidebar's header for the
  server's own menu. A server's rows each have an icon (`server_icon`). The menu
  its name drops down has Discord's groups (`header_group`): Server Boost, which
  opens the boosts dialog; Invite, Server Settings, Create Channel, Category and
  Event, and App Directory (with Manage Server; Discord's page, in the browser);
  notifications and privacy; Edit Per-server Profile and the channel list's
  switches; Report Server (not for one's own) and Leave Server; then Copy
  Server Info, a submenu with its name, its link and, under Developer Mode, its
  id, and View Server Icon.
- `person.rs` builds someone's menu from `person_choices`, in Discord's
  order. Right-click a member in the member list. A choice that needs asking
  first (a note, unfriending, blocking, a timeout, a kick, a ban) opens the
  person dialog; the rest send the core's `Action` at once.
- `voice.rs` adds a voice channel's choices to the menu of someone in it,
  from the core's `voice_person_choices`, as one menu: Mute, Mute Soundboard
  and Disable Video for this account alone, Move To, Server Mute, Server
  Deafen and Disconnect, or one's own Mute and Deafen, each box as it is
  now. In the call this account is in, `Menu::head` draws their volumes over
  the rows (`popups/person.rs` of `icebreak-rune-calls`).
- `notify.rs` has the mute times and the notification levels and switches a
  server's, folder's, category's and channel's menus share, and the
  Servers list of a folder's menu.
- `choose.rs` carries out the chosen row. Copy ID and Copy Link go to the
  clipboard, and View Server Icon opens the large icon in the browser, on
  the next frame (`Ui::copy`, `Ui::open`).

In the compact layout the same rows draw as a bottom sheet (docs/client/rune.md,
"Compact layout"), as tall as its rows and scrolling once they'd fill the
window.

A category's menu has Collapse Category and Collapse All Categories under
Mark as Read, ticked while folded (`crates/icebreak-rune-kit/src/category_folds.rs`).
Folder Settings, in a folder's menu while Discord is connected, opens its
name (its servers' names suggested while it has none) and its colour
(`server_dialogs/folder.rs` of `icebreak-rune-server-admin`); Done shows both
at once and saves them to the account's server list, as Discord keeps it.
Close all folders closes every open folder, and shows only while the core has
one open. A profile activity's More menu
(`menu/activity.rs`) has View All Activity and, on one's own game, Manage
Privacy; a message's menu has Copy selection while words are selected in the
timeline (`Ui::selected`, kept as the selection changes and carried by the menu
as it opens).

A message's menu is `message_menu.rs` of `icebreak-rune-timeline`. After
Copy Text and Pin Message it has Bookmark Message and Create Reminder, which folds its times
open in place as Apps does (`message_menu/saved.rs`; see [bookmarks and
reminders](../discord/messages.md#bookmarks-and-reminders)). They show only
where the room's network has saved messages. Speak Message comes after
Copy Message Link, as Stop Speaking while that message is read, and Report
Message is in red under Delete Message, before Copy Message ID
(`message_menu/read_report.rs`; see
[messages](../discord/messages.md#reporting-a-message)).

Plugin rows are in the place menus and a person's (see [Rune](rune.md)).

Not ported: most rows' icons outside a server's menus, plugin rows in the message, composer, picture
and emoji menus, and a menu staying open to tick several switches (a chosen row closes
the menu).

Beside the menus, `crates/icebreak-rune-kit/src/info_cards.rs` has the role card (who has the role)
and the mutual server card (what it is, and Go to server), and
`crates/icebreak-rune-nav/src/browse.rs` Browse Channels, with its search, Follow category switches
and a button on each channel.
