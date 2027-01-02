# Rail and sidebar

On the Rune desktop, 40 px server tiles sit in a 72 px rail. The rail and
sidebar scroll independently above a shared account panel. The DM search
occupies the header, with New DM beside the Direct Messages heading.

The rail (`view/rail.rs`) holds, from the top: the DM home (the logo; its
badge counts DM mentions and friend
requests), on a phone or tablet the Inbox's tile
(the title bar that holds its button on the desktop isn't there), the DMs with unread messages, a line, then the servers and
folders, then the "Add a server" tile after the last of them, which opens Join a Server (a plus
cut from a disc on the ground a tile has at rest; it has no menu and is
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
icons by default, with its colour around them. With **Use plain folder icons** on in Appearance, it
shows the same coloured folder icon as an open folder. In either case,
a closed folder shows the speaker only for the call this account is in.
The icon rail builds rows near the visible area using the height and
scroll position reported on redraw. The rail reports them even when all
rows fit, so it can recover a stale viewport when the window reopens or
a folder closes.

Desktop channel menus are 198 px wide. Check marks sit after the label,
and the menu scrolls when the window cannot fit all the actions.

A right click on a server, a folder or an unread DM opens its menu, the
one its row in the sidebar opens. A folder's starts with Mark Folder as
Read, greyed while none of its servers has anything to read, as Discord's;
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
Mark as Read does.

The DM sidebar (`crates/icebreak-rune-nav/src/channels/direct.rs` and
`crates/icebreak-rune-nav/src/sidebar_top.rs`) opens the quick switcher
from "Find or start a conversation" by default. Turning off "Search DMs
with the quick switcher" (`dm_search_switcher`) replaces that button with
a name filter that clears when you leave the DM list.

The newest conversation is first. One that gets a message goes to the top,
and the rows move for it wherever the list is scrolled to, as Discord's do
(`no_scroll_anchor`); within six rows of its top, the list goes up to show
it (`direct::came_first`).
Opening an unread DM from its tile on the rail scrolls the list to its row.

Friends and Message Requests are 38 px rows, 40 px apart. Under Direct
Messages, each 44 px conversation row shows presence on the avatar and
activity below the name when available. Group DMs show the member count
there. A game, music or a stream shows as a green icon and its name. A
person's avatar decoration, name font and server tag show as they do on the
friends list, under the same Appearance switches. Names and activity are one
muted grey at rest; the pointer on a row, or opening it, brings out the
name's colours and the person's nameplate. An unread
conversation has a bold name and a pill at the list's edge; its mention
count is on the rail only.

The DM home comes back as it was left: on the conversation open there.
If a screen such as Friends was open over it, none was opened yet, or that
conversation is gone, it shows the friends list.
Hovering or selecting a conversation reveals the same Close DM or Leave
Group action as its menu. Leaving a group requires confirmation.

A line frames the sidebar, over it and on both sides, round at its top left
corner, the right one going on past the account card; a phone's has none. The server sidebar
(`crates/icebreak-rune-nav/src/channels.rs`) opens
the server menu from the name or chevron. Pinned channels come before
categories, including visible empty categories. Click a heading to
collapse it or right-click for its menu. The list keeps the selected
channel, unread channels, mentions and busy voice rooms visible. The
window saves folds under `collapsed` by server and category ID and
publishes the IDs to plugins. Where permitted, the + opens channel
creation inside that category.

Channel icons distinguish rules, announcements, media, stage, voice,
forums and text, including locks and age restrictions. Unread channels
have a mark on the left edge. Consecutive threads and forum posts connect
to their parent with a curved branch. The forum row counts its posts
with something new, "2 New" at its end: unread ones this account follows, and
those made since the forum was last read that it neither follows nor has opened
(`ChatServer::new_posts`, as Discord's web client counts them). It includes their mentions without changing the server
badge.

Hovering or selecting a channel reveals its available actions, including
Create invite and Open chat for a voice channel with readable messages.
Open chat leaves the voice connection alone. A capped voice channel
shows occupancy and limit side by side, such as 03 and 04. This pill
stays off selected or locked rooms and gives way to a mention badge.
A busy
voice channel lists who is in it, a 32 px row each under its own
(`channels/voice_people.rs`): their picture, ringed while they speak, their
name and server tag, and their camera, LIVE, mic and headphone marks. The
call this account is in is in the call's order, this account first, there
as soon as it joins; this account in the call from another client is dimmed
until pointed at, without its marks, its tooltip "Connected on another
client"; anyone else's, made only under the pointer, "In voice for 12m" when
Icebreak saw them join. The channel's row says how long the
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
menu does, with Invite to Server and Apps in submenus.

A server's top: with a banner, the picture with a
shade over its top and the name and chevron in white on it, the banner
asked for only while the server is open; Invite people beside the name for
those who may invite; under it, while the server shows its Boost progress
bar and Appearance's "Show boost goal" is on, the Boost Goal pill (its boosts of
33, filled in pink; in a sidebar under 218 px its count drops "Boosts" and its
chevron); then, drawn as channel rows, the Events row on a
server with events or one where this account may create them, the Browse
Channels row on a Community server while Discord is connected ("Channels &
Roles" where the server has onboarding, whose answers that page changes), and the
Server Boosts row for an administrator, with a line under the last. Events
unfolds under its row: each event with "Happening now" or when it starts and
where, which opens its card, or "No upcoming events"; then Create Event for
those who may. The pill, Server Boosts, and
Server Boost first in the server's dropdown, open the boosts dialog
(`crates/icebreak-rune-server-admin/src/boosts.rs`): the level, the boosts on a bar to Level 3, what the
next level takes and each level's perks. A verified
server's name has Discord's green badge before it
(an icon in its own colours), a Community server's the
Community badge, and another at Boost level 1 to 3 its
number in a scallop. At a Boost level
the badge is pink, and its tooltip says the level.

Suggested heads the list of a server's channels with one or two worth a look
further down (`crates/icebreak-rune-kit/src/suggested.rs`). Which ones is
Icebreak's own choice, as how Discord's client picks them isn't documented:
those with the highest channel affinity (`GET /users/@me/affinities/channels`,
asked for once each time Discord connects) that are unread, not muted, locked,
a thread or a voice channel, and not among the list's first ten rows. Without
scores there is no section. One that's open stays until the list next changes
with another open, so reading it moves nothing. Its X takes a channel out for good,
kept on this device (`suggested_dismissed` in `layout.toml`).

The account's card (`crates/icebreak-rune-nav/src/account.rs`) spans the foot of both, the account's
nameplate behind it unless Appearance turns nameplates off or a plugin hides
the account's identity: the avatar with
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
status's popover once Discord is linked: the banner, the name, username,
tag and badges, which are asked for as the pointer comes onto the card,
then the custom status and the account's choices. Right-click the account avatar
in the dock or click the larger avatar in the popover to open it in the
image viewer. Without a linked Discord account, clicking the dock avatar
opens it directly when an image is available. The mic and headphones mute and
deafen in a call, greyed while it joins or leaves; out of
one they set whether the next call starts unmuted or deafened. The carets
beside the mic and headphones, or a right click on either, open the input
and output [device menus](calls.md), and a muted
or deafened one and its caret are red on a red-tinted ground. Settings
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

On a touch screen a long press lifts a tile or a row that may be dragged, so
it can't also open the menu at once: let go within 10 points of where it was
lifted, it opens the menu and moves nothing (`Window::held_in_place`).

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

## Opening a conversation

A conversation chosen anywhere shows once its messages are here. Its row is
marked at once, and what was on screen, a conversation or the friends page,
stays until then, so no empty timeline or "loading" is ever drawn
(`Opening` in `crates/icebreak-app-state/src/state/opening.rs`,
`rooms/opening.rs` in `icebreak-app-conversation`). What the backend says of
the one on its way is held and applied in the frame that shows it, which
lands with no animation. An unread one waits for the messages around its
divider, and a jump for those around its target. One that can't load, or a
connection that goes, shows it to say so; a second choice takes over; one
closed meanwhile leaves what's on screen. Typing shows it at once, as the
text is meant for it, and Enter with nothing typed does nothing until it
shows. On a phone its page comes in then too. Forums, locked channels,
calls and Matrix rooms open at once, and so does the first conversation, as
nothing is on screen to keep.

It also waits for what its first screen draws: avatars, emoji, tags' badges,
photos and the cards of invites (`RoomsOpeningHelpers::awaits_pictures`).
`first_look.rs` reckons which messages those are from the least each takes in
a window this high, and asks for them before anything shows. Beside them it
waits for the faces and nameplates of the first screen of members and the
Activity cards' pictures (`icebreak-rune-people/src/ahead.rs`), and, for a
server with no Activity panel on screen yet, for who that panel may show
(`awaits_activity`): it would push the members down. A picture that
can't be had (`MediaEvent::NoPicture`) holds nothing up, and after 1.5 s the
conversation shows without the slow ones (`PATIENCE`): each has its place
held at its final size, so nothing moves as it comes. The sidebar of another
server or of the DMs takes the last one's place at once, without a fade.

So that this wait is rarely seen, recent DMs and unread channels are fetched
after connecting, and where a click will go is fetched ahead of it
(`Action::Prefetch`, `icebreak-rune-nav/src/ahead.rs`): a DM's or channel's
row, a picture the viewer opens on ([timeline.md](timeline.md)), or the channel
a server's tile opens on, once the pointer has rested on it for 60 ms, and at
once as the button goes down, since it opens as the button comes up. A finger
waits 25 ms, less than a tap takes: a flick has begun to scroll by then, which
takes the press away.

What the sidebar shows is fetched before anyone points at it
(`Action::RoomsInView`, `icebreak-rune-kit/src/in_view.rs`), which is what a
phone has in place of a pointer resting: as it scrolls and as its rows
change, the core picks the likeliest to open next
(`rooms/in_view.rs` in `icebreak-app-conversation`), those that mention this
account first, then unread ones that aren't muted, then the most used by
Discord's own counts, which the quick switcher ranks by too. A server's
channel that's none of these isn't fetched; DMs are, in their order. On a
phone this goes on while a conversation covers the list, as it's a swipe
away.

What's fetched is the page it opens on, which for one with many unread is
around its divider, and that page's pictures are put on disk with it
(`discord_text/ahead.rs`), as many messages' as the media policy loads
nearby. Few are fetched at once; see
[the messages kept](../discord/messages.md). With
`ICEBREAK_LOG=icebreak_app_conversation`, the log says how long each
conversation took to show after its click.
