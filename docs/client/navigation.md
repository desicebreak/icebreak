# Rail and sidebar

On the Rune desktop, 40 px server tiles sit in a 72 px rail. The rail and
sidebar scroll independently above a shared account panel. The DM search
occupies the header, with New DM beside the Direct Messages heading.

The rail (`view/rail.rs`) holds, from the top: the DM home (the logo; its
badge counts DM mentions and friend
requests), the DMs with unread messages, a line, then the servers and
folders, then the "Add a server" tile after the last of them, which opens Join a Server (a plus
cut from a disc on a raised ground, a step toward the rail's at rest; it has no menu and is
there while Discord is connected or in the preview). A message in the DM
being read (its newest message in view, the window in front) shows neither on
the rail nor in the DM home's count while its read is on its way to Discord,
as Discord's client marks it read as it comes; scrolled up, or with the window
behind another, it shows. A server without an icon shows its
initials, smaller the more letters it has, as Discord's server list sizes
them (18 px for one or two, 16 for three). Each tile has its pill at the
rail's edge (open, pointed at, unread), its mentions in a red badge that
briefly grows when its count increases, a
speaker at its top right, and its name in a tooltip;
a server out of reach in a Discord outage shows faded, its tooltip "Name
(unavailable in a Discord outage)". The server's menu offers View Server
Icon when it has an icon. While a server's invites are paused,
its tooltip says "Invites paused for this server" under its name, only to
an account that may Manage Server (`ChatServer::invites_paused_until`,
which the core leaves empty for anyone else), as Discord's server tooltip
does; the line is made under the pointer only, which checks when they
resume.
The speaker is green while this account is in a call there, and grey
while others are in a Discord server's voice channels. It follows
Discord's server list (GuildMediaStateStore): a screen when someone
shares theirs, else a camera when someone has theirs on, else a speaker;
in the call this account is in, a screen only for its own share. Those
counted are in voice channels this account may see, other than Stages,
the inactive (AFK) channel and muted channels (Discord leaves out only
a channel muted itself, not one in a muted category), and aren't
blocked or ignored. A muted server shows none unless this account is in
a call there.
Under the pointer, a server with people in voice has a card for its
tooltip, made then and only for it: its name, the paused invites' line
when it has one, then each busy voice
channel's name, by a screen when someone in it shares theirs, else a
speaker, over its people's overlapping faces, the first four channels
and six faces each, with how many more. Discord's card puts everyone in
one row; by channel, it says who is together. A muted server still lists
them.
Click a folder to show its servers on a strip of the folder's colour.
Click again to close it. In a combined server tree, the same click
shows or hides the folder's servers immediately, even when the selected
channel stays open. A closed folder shows its first four servers'
icons by default. With **Use plain folder icons** on in Appearance, it
shows the same coloured folder icon as an open folder. In either case,
a closed folder shows the speaker only for the call this account is in.
The icon rail builds rows near the visible area using the height and
scroll position reported on redraw. The rail reports them even when all
rows fit, so it can recover a stale viewport when the window reopens or
a folder closes.

Desktop channel menus are 198 px wide. Check marks sit after the label,
and the menu scrolls when the window cannot fit all the actions.

A right click on a server, a folder or an unread DM opens its menu, the
one its row in the sidebar opens. A folder's starts with Mark folder as
read, greyed while none of its servers has anything to read, as Discord's;
while Discord is connected and knows each server's settings, Mute folder
(the server menu's times beside it, a click on the row itself muting until
it's turned back on; Unmute folder once all are muted, with when the last
mute ends) and Notification settings (a level checked when every server
has it, the switches ticked when every server has them on) change all its
servers in one request. Servers lists them
beside the menu, each saying how it notifies, and a click goes to one; a
right click on one opens its own choices beside the list: mute for each time or
Unmute server, its levels and its two switches, which change that server
alone and leave the menu open, a level or a switch checked in place.
Close all folders comes last while a folder is open.
A middle click on a server or a folder marks it all read, as its menu's
Mark as read does.

The sidebar (`crates/icebreak-rune-nav/src/channels.rs`, `sidebar_rows.rs`, `crates/icebreak-rune-nav/src/sidebar_top.rs`)
shows, on the DM
home, the search field (which keeps the DMs whose names hold its text,
and empties as the rail goes elsewhere), or with "Search DMs with the
quick switcher" on (`dm_search_switcher`, off by default) "Find or start a
conversation", a button drawn as a field that opens the quick switcher, as
Discord's does,
Friends and Requests (rows 38 px tall, in the navigation greys), "Direct
Messages" and each DM with its person's
presence, the voice channel they're in (a click goes to it, in its
server) and what they're up to; a Discord DM's row, under the pointer or
while selected, has a close button (an x), which closes the DM as its menu's
Close DM does, or for a group asks to leave it as Leave Group does; in a
server its name, which opens the server's menu, then its pinned channels,
then each category's heading and channels. A category folds on a click,
keeping the open channel, unread ones and busy voice channels, as
Discord's does; under the pointer its heading offers a "+" that makes a
channel in it, where this account may. A channel's row shows its kind's
icon, its unread mark at the sidebar's edge, its mentions, and muted or
locked faint; a forum's row counts its unread posts in a bold number
where a text channel's mentions go, and its badge the mentions in its posts
(the row alone: the server's badge counts each post already). Listed threads
and forum posts have a curved connector under the parent channel's icon.
Its 2 px stem starts one pixel below the parent row and spans the gaps
between threads. The arms are 2 px thick and curve into the stem. The
last arm ends the stem with a taller outer bend. A channel's row under
the pointer or while selected offers Create invite, to that
channel, for those who may invite. A capped Discord voice channel shows
Discord's limit pill, who is in it against its limit, zero-padded (`03`
then `04` on a stronger ground), in the subtle ink even when full; not on
the open channel nor where this account may not connect, a mention badge
takes its place, and it takes the call's clock's. A busy
voice channel lists who is in it (the call this
account is in, in the call's order: this account first; this account in
the call from another client dimmed until pointed at, without its marks,
its tooltip "Connected on another client"; anyone else's, made only under the
pointer, "In voice for 12m" when Icebreak saw them join) and how long the
call has gone on, which a timer set for the next whole minute brings up
to date only while one shows (the same timer as open polls', the
Activity panel's cards' and Active Now's); under the pointer, a card beside its row names who is there
(how many, who is live or filming, the first eight and how many more), put
away by a click or its menu until the pointer leaves. A voice channel with a chat offers Open chat on its row under
the pointer or while selected, which shows the chat without joining; the
header's button goes back to the call's view, or to the chat again. A right click on
a row opens its menu (`crates/icebreak-rune-people/src/menu/`), built from the core's
`menu_choices`, at the pointer, each row with its icon. A server's
menu mutes it (for a time, in a submenu, or until it's turned back on
with a click on the row itself) or unmutes it, saying until when; its
Notification settings' submenu picks the level and ticks Suppress
@everyone and @here and Suppress all role @mentions; Hide muted channels
and Show all channels are boxes ticked in place. A channel's or category's
mutes it the same way and picks its level (or its category's or server's
default, named under it); the header's bell opens the open channel's
mute and levels under it, 6 px down from its left edge. Pin and Unpin, Add to and Remove from the channel list,
Unfollow category, Join and Leave thread, Invite, Create channel and
category, Duplicate and Delete, and Leave server go to the core, those
that ask first or need more opening their dialog (see
[dialogs](dialogs.md)). A menu
taller than the window scrolls, kept inside it. A
DM's menu mutes it for a time and, for its person, offers what their own
menu does, with Invite to server and Apps in submenus.

A server's top: with a banner, the picture with a
shade over its top and the name and chevron in white on it, the banner
asked for only while the server is open; Invite people beside the name for
those who may invite; under it, while the server shows its Boost progress
bar, the Boost Goal pill (its boosts of 33, filled in pink; in a narrow
sidebar its count drops "Boosts", then its chevron, before "Boost Goal" is
cut); then, drawn as channel rows, the Events row on a
server with events or one where this account may create them, and the
Server Boosts row for an administrator. Events' menu lists
each event with "Happening now" or when it starts and where, or "No
upcoming events" greyed; an event's row does nothing. Server Boosts, and
Server Boost first in the server's dropdown, open the boosts dialog
(`crates/icebreak-rune-server-admin/src/boosts.rs`): the level, the boosts on a bar to Level 3, what the
next level takes and each level's perks. A verified
server's name has Discord's green badge before it
(an icon in its own colours), a Community server's the
Community badge, and another at Boost level 1 to 3 has the level, its
number in a scallop, before the name.

The account's card (`crates/icebreak-rune-nav/src/account.rs`) spans the foot of both: the avatar with
its decoration and presence, in a green ring while the microphone carries
voice in a call (without a Discord presence, in the preview or a Matrix
build, a dot instead: the accent in the preview, green online, grey
offline), the name and status (the username under the
pointer), and
the mic, headphones and Settings, drawn as Icebreak's icons (a crossed
mic or headphones while muted or deafened, a chevron for each caret, a
cog). As Discord's, the buttons keep their
carets at every width and the name and status are cut with "…" to what
they leave. When Discord is connected and no activity or custom status
takes the line, it shows the chosen presence, including Invisible.
The avatar and the name open the
status's popover once Discord is linked. Right-click the account avatar
in the dock or click the larger avatar in the popover to open it in the
image viewer. Without a linked Discord account, clicking the dock avatar
opens it directly when an image is available. The mic and headphones mute and
deafen in a call, greyed while it joins or leaves; out of
one they set whether the next call starts unmuted or deafened. The carets
beside the mic and headphones, or a right click on either, open the input
and output menus (in a call the call's, with the mic's level and the
output's volume), and a muted
or deafened one sits on a dark ground with a faint seam before its caret. Settings
open on the section they last showed, My
Account at first. While
Icebreak is offline (not in the preview), Reconnect stands before Settings
and connects again at once (`Action::RetrySync`), greyed while a sync
runs. The call's
dock sits above the card while this account is in a call (see
[calls](calls.md)).

In a voice channel someone is in, each person's row shows them speaking
(a green ring), muted or deafened, and LIVE while they stream, which
watches the stream on a click, joining the call first. A click on the
row opens their card at the pointer, and a right click their voice menu.
In a narrow sidebar the name gives way first, cut with an ellipsis but
keeping its start, and then the server tag and a plugin's badges drop,
each whole, so that LIVE and the mute marks keep their room and nothing
is drawn over them.

Open folders, folded categories and Developer Mode (which shows Copy ID)
are kept in the data folder's `layout.toml`. Each change sets its one key
in the file, written through a file beside it renamed over it
(`icebreak_core::layout_file`), and a key that doesn't read loses only itself.

A link, a mention or any other way into a conversation in another server
or the DMs shows that conversation at once, as Discord's client goes
straight to a link's channel: the channel last open there doesn't show
on the way, so a forum there isn't read.

Browse Channels (`crates/icebreak-rune-nav/src/discover.rs`),
from the top of a Community server's list, takes the conversation's place:
a search of the channels' names, then each category's heading with its
Follow category switch and its channels, each with its icon, name, topic,
View, Open or Join, which does what a click on the channel in the list
does (Join joins a voice channel's call), and a box ticked while the
channel list follows it; a
click on the row ticks it or clears it, unless its category follows it.

## The rail in Rune

`crates/icebreak-rune-kit/src/rail.rs` works out the rail's rows from the core
(the DM home's marks, the unread DMs, Favorites, each server and each
folder with its servers while it's open, Add and Discover) only when what
they're made from changes: one hash of the core's list version, the open
place, the voice call, the friend requests and the plain-icons choice is
compared each frame, and nothing is allocated for it. `crates/icebreak-rune-nav/src/rail/` draws
them: a tile's pill is tall while it's open and a dot while it's unread, its
mentions are a red count, and a speaker on its corner (green in a call this
account is in) says people are in its voice channels. An open folder wraps
its servers in its colour. The folders left open are the core's
`open_folders`, kept in `layout.toml` under the iced window's key and told
to the core as the window starts (`crates/icebreak-rune-nav/src/area/rail.rs`). A right click opens the
place's menu and a middle click marks it read.

A server or folder is dragged with Rune's payload drag (`crates/icebreak-rune-nav/src/rail/drag.rs`):
over a tile's edge a line says the drop is before or after it, over a
server's middle an outline says it makes or joins a folder, and the drop
sends `Action::FileServer` as the iced window does. What iced's tooltip says
under a server (who is in which voice channel) isn't drawn: Rune's tooltip is
a text. The pill is half tall under the pointer (the tile is a hover group,
and its pointed pill and its dot swap on `group_opacity`).

A channel or category of a Discord server is dragged the same way in the
sidebar (`crates/icebreak-rune-nav/src/arrange.rs`): the list works out its places (`lists::Places`,
the categories and channels after the pinned ones and before the voice
channels left over; none while it is filtered), the core says which this
account may drag (`Application::draggable`) and drop on (`droppable`,
`landing`), the rows it can't land among dim, a line shows where it lands
(above a row when dragged up, below when down), and the drop sends
`PlaceAction::MoveChannel`, which may first ask about the category's
permissions. Rune draws the ghost, scrolls the list near its ends and
cancels on Escape. A category with no channel in it lists no heading, so
it can't be dropped on.
