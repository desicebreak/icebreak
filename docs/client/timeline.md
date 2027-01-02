# Header and timeline

Short timelines sit just above the composer. Its field and controls share a rounded border. Avatars without a picture show
a white initial on a stable background colour chosen from the name.

The desktop channel header spans the timeline and member list, which share the chat background. On compact screens the member list opens on its own page.

The header (`crates/icebreak-rune-timeline/src/header.rs`) shows a DM's avatar and
presence or a channel's icon, a thread's channel (which leads back to it),
the name, a channel's topic on one line after a dot (ending in an
ellipsis where it is wider than the room the buttons leave it), what a DM's person is
up to; then the room's buttons in this order (in a Discord DM with
someone who isn't a friend, Add Friend, or Accept Friend Request in the
accent when they asked; calls, threads, notifications, pins, add people,
the member list, the profile) and the search box. Each button is the icon
the iced toolbar drew for it (a phone, a camera, the thread, a bell or a
crossed one while muted, the pin, a person with a plus, the people, with a
group's count beside them, a person; the Inbox after the search),
its words its tip and what a screen reader says.

On the desktop, Pinned Messages opens a 420 px wide popover under
the pin button. The conversation and member list stay in place. Escape,
a click outside or the close button dismisses it. On a phone it takes
the full page, with Back returning to the conversation. Other header
popovers open under their buttons and close on Escape or a click outside.
Clicking a channel's topic shows it
in full under its line, its left edge level with the line's, with its
own line breaks, mentions and links, until Escape, a click outside or
another room; the core says which is open, and the
window keeps only the rows it built while one shows. Pinned Messages lists
the conversation's pins as found cards (`found::Found`), a click or Jump
showing one, or says why it can't. Threads lists a channel's threads as
Discord's list does: the joined, other active and older ones under their
headings, older ones loading as a scroll nears the end, Enter in its
search finding threads by name, Create starting one, and a thread clicked
opening in its place (with Shift beside the channel). Select Friends
picks friends to add to a DM, saying how many more the group can take,
Create Group DM or Add to Group adding them. A Discord group DM's icon
and name in the header are one button, as Discord's are, which opens
Edit Group, a dialog (see [dialogs](dialogs.md)) rather than a popover.
A thread open in its place has the header's More, its menu as the
sidebar's.

The search box is 244 by 32 px when space permits. The magnifier focuses
the field. Typing replaces it with Clear inside the same outline, keeping
the header buttons and filter anchor in place. The 356 px filter
popover ends 4 px inside its right edge and lists each filter above an
example.
Enter searches the DM or the channel's server. Results replace the member
list below the header in a column up to 420 px wide. The box stays in
place. The results show how many messages matched, the newest
first as found cards, a server's under their channels' names, Show more
for the next page, a click jumping to the message in its room. A right
click on a result opens its menu: Copy Message
Link, and with Developer Mode on Copy Message ID and Copy Author ID. Its
rows carry what they copy in their `key`, as a
result needn't be in the timeline; a result with no Discord id has no
menu. Close, Escape or clearing the box ends the search and lets go of
the cards.

Over the timeline, and under the header of a voice channel's call
(`banners::view`), stacked from the top: the
preview's "Local preview: sample data" line, the note that the GPU
couldn't start, Matrix's verification while
the device isn't trusted, and the core's notice (`AppState::notice`) with
Dismiss.

The timeline (`timeline/`: its rows' looks, the view, scrolling and clocks each a file; one message's content in `message/`: its embeds, attachments, reaction chips and hover bar each a file) groups
messages from the same person within seven minutes on the same local day, unless
one starts the unread section, replies, answers a command or is a notice. Each message's time is
worked out as its row is made, and again at midnight (a timer set for it
while a timeline shows), so today's become yesterday's. The first message at the start of history and each new local day have a date divider.
The first unread message shares that line when both fall together. A
message that mentions this account (or replies to its message, while new)
is tinted marigold with an edge. The first row holds the history's edge:
"Earlier messages" (loading, or failed with a retry), the conversation's
start, or Discord's welcome at a server channel's start. Until a
conversation's first messages come, rows the shape of messages hold its
place in the main timeline and the thread beside it. The skeleton fades
out as the history appears. A short history is held down over the composer
using the row heights from the current layout. A view within the 8 px
padding below the last message follows the bottom as messages arrive.
The timeline reports leaving that padding immediately, so a new message
or a read marker update can't pull the view back down. A conversation with
unread messages opens at the "New" divider, which stays until the conversation
is left, under a bar over the timeline's
top, as wide as the messages, that says how many messages are new and since
when, jumps to the divider, and has Mark as Read at its end, until the
newest is read: when the new messages all fit, the bar never shows. A window
of older messages has the pill back to the present floating over it
(`present_pill.rs`), which its end leaves room for, and its last row ends
with "Newer messages" (loading, or failed with a retry); a reply's line
jumps to the message it quotes and tints it a moment. Sending a message goes
to the end, so it's seen. The jumps are
`timeline_place.rs`'s, as is what counts as read: a Discord conversation is
marked read while its newest message is in view, the window is in front and
nothing covers the timeline (Settings, or a phone's other pages), and a thread
beside it while its own newest is. Scrolling near the
top asks for earlier history, and near the end of a window of older
messages for newer, until it reaches the present; after a failure, each
waits for its retry.

A reply's line starts over the avatar: a spine from the avatar up to the
answered author's face, "@name" in their role colour, their tag and the first
line of what they wrote. A message shows the line above it (that quote, or who
used the command it answers), the author line, its text, `(edited)`, its pictures,
a file's card (its name and size, 432 px wide), link previews and bots' cards (a bar of
their colour, site, author, title, description, fields, pictures,
thumbnail and footer), stickers, a poll, a voice message, an app's
components, and reactions. Cards are up to 432 px wide. When you can remove
a preview, the × takes 20 px beside the card. The description can use the
card's full text width even under a short title. A theme's ground, art and
outline stop at the card's edge.

The author line has the name (in its role
colour, else the brightest white; a display name style's font always shows,
its colours only while the pointer is on the message, the keyboard is on it or
its menu is open, as in the DM list: `icebreak_rune_kit::person_name`), the server tag, a green star for an
author who joined the server in the last week (`new_member`; not a bot, not
one who left and came back, and not in a server itself under a week old, as
Discord's client marks them), and, in a forum post, an "OP" tag for the
post's author unless the APP tag is there; a reply's line quotes the
author's tag a little smaller. If the quoted message has an image
attachment, an image icon follows the quoted words.
Before the name, a red clock marks an
author who is timed out, only for an account that may time them out
(`author_timed_out_until`, which the core sets; see
[servers](../discord/servers.md#a-server-members-menu)); its tooltip reads "This is
only visible to moderators and indicates this user is timed out." The row
checks the end when it's drawn, as Discord's client checks it when it
renders, so nothing wakes for it. A notice shows its icon in place of the avatar
and its words in Discord's wording, what they name (a pinned message, the
pins, a thread, the thread list) opening on a click; under the notice of a
thread's start is the thread's card. An app's answer still to come says
"{app} is thinking…", and "The application did not respond" once it's 15
minutes old.

Accessibility's Compact display (as Discord's
`.compact` CSS) puts every message on its own line, grouped or not: the
clock alone at 0.6875 of the text size, the avatar at the text size if
Messages' Show user avatars is on, the name and its tags, then the text,
whose first line runs on after the name (em spaces lead its first line, which links, selection and copying
skip) and whose wrapped lines, pictures, embeds and reactions keep to a
column 5rem in. A first part that isn't a line of words (code, a quote)
starts under the name. A reply's quote is a "↪" line above its text.
Groups have no gap
until Space between message groups gives one (which also sets Default's). A theme with its own message layout keeps it.

The author's avatar and name open their card, and a right click on either
opens their menu, not the message's; the name is underlined under the
pointer. On the line over an
app's answer, the person who used the command opens their card, and a
slash command, where one may write, is written in the composer
(`OverlayAction::SlashQuery`) with the keys there.

- Pictures: one shows at its own size, several as square
  tiles two to a row, scaled down to the room there is. A tile has a
  placeholder of its final size until the picture or its fitted still is ready. The message
  then shows through transparent pixels and around smaller pictures.
  A picture's corners are 4 px round. A moving picture the star
  could favourite wears a "GIF" badge in its top left while it isn't
  playing (GIF animation or all animations off, motion reduced, or the window
  not in front under "while Icebreak is focused"), as Discord's does. A spoiler's
  picture is blurred under a cover until clicked. Copies at a tile's size
  are made off the window's thread and dropped once
  no view shows them. On the message under the pointer each picture and
  video has Save in its top right corner, and a GIF under the pointer a
  star in its top left that adds it to the favourite GIFs or takes it out, asking for
  them as the pointer comes onto it. A link preview's pictures have
  neither; a video's poster there that doesn't play here (YouTube's) shows
  a play mark and opens the video's page. A thumbnail beside a card's
  text is pressed as a gallery's picture is. A
  picture clicked shows large: the full picture, never its preview, fitted
  beside its bars in the current window layout. It's asked for once the
  pointer has rested on the picture for 60 ms, as a DM's messages are
  ([navigation.md](navigation.md)), and at once as the button goes down, so
  it's mostly here by the click; the pictures a step either way are asked
  for as it opens. The last four stay decoded until the conversation closes
  or memory runs short (`ImagesAhead`). One still on its way leaves the
  room empty, and says that it's loading only after 0.4 s. Above it (`viewer/bar.rs`) are who sent it and when, its name, its place among the
  message's pictures, type, size across and size on disk, and an icon button
  with a tooltip for everything one may do, with no menu of more: Zoom In;
  the GIF's star, Copy Image, Copy Media Link, Save, Share (where the system
  has a sheet) and Open in Browser; Reply, Forward and Jump to Message, which
  close the viewer; Copy Attachment ID, read from a Discord attachment's
  address; and Close. One that copies turns into a tick. Those the picture or its message can't take aren't
  there. On a phone they are a bar at the foot, in as many rows as they need.
  Several pictures show in small (`viewer/strip.rs`), down the left of a wide
  window and along the foot of a tall one, all at once: a press shows one. Round
  buttons and the arrow keys step through them, and why it can't show when no
  source has it. Escape, Close or a click outside closes it, and
  the core lets go of it. Zoom is Discord's one toggle (`crates/icebreak-rune-timeline/src/viewer_zoom.rs`: `El::scale` and `El::offset` inside a clipped room): Zoom In, or a click on the
  picture, grows it to 2.5 times its fitted size (about the point clicked),
  over as much of the room as it then covers; a drag or the wheel moves it
  there, and a click without a drag or Zoom Out fits it back. Stepping to
  another picture fits it too. Reduce Motion zooms without the move. A finger zooms with a pinch or a double tap and steps by pulling a fitted picture sideways ([rune.md](rune.md#compact-layout)).
  A right click on a picture or
  video, there or in the timeline, offers Copy Image, Save Image or Video,
  Copy Link and Open Link, after the message's own rows
  (alone when the message has none).
  Saving, from there or a file's card, asks where with the system's
  dialog, offering only the file's own name. Discord downloads stream to a
  temporary file in the chosen folder, up to 1 GiB, and one cut short goes on from where it stopped. The download replaces
  the destination only after it finishes.
- A video (`playback.rs`) shows its poster with a play mark; clicked, it
  plays in its cell, its frames coming through the stream worker's shared
  mapping as a watched stream's do. While the
  pointer is on it, or it's paused, its controls lie over the picture's
  foot (`playback/controls.rs`): play, the time, a track to press or drag
  through it, mute with the volume's track beside it, and full screen;
  Save and Close are at its top right. A click on the picture plays or
  pauses it. Full screen (`playback/fullscreen.rs`) fills the window with
  the same controls. Its frames follow the size it shows at. In full screen it takes the keys
 : Space plays or pauses, Left and
  Right move five seconds, Escape brings it back; a right click on it
  opens the video's rows of the menu alone. In the compact layout a
  picture, poster or video is at most as wide as its column and keeps its
  shape; for fingers the controls have no volume track, and leave out the
  time where the picture is under 330 px wide.
- Stickers show at 160 px, playing if they move (Lottie ones as the core
  renders them).
- Custom emoji are pictures in the text's line, with no gap of their own
  between two written side by side, larger when the message is
  only emoji; a copy gives back their `:name:`. An animated one plays
  while pictures play: in a message's text or reply
  quote in the timeline or the thread beside it, which hands it to the piece as a
  moving picture over its span (`Piece::moving`), in its reaction chip,
  and in the hover bar's and the menu's quick reactions when this
  account may use it there. Text in no timeline row (a bio, a topic, a
  found card, or the composer's reply bar) shows its still.
- A poll lists its answers to pick, one or several, then
  Vote, faded while none is picked; once voted or ended it shows each
  answer's share as a part of a track, and Show results looks without
  voting. This account's own vote keeps its check as the poll closes. Its time left counts down. With the
  shares showing, a click on an answer opens the Reactions window on who
  voted for it ("Votes", the answers down its left), and
  one on the votes so far opens it on the first answer. In a found card
  (`crates/icebreak-rune-kit/src/poll.rs`) the poll is the same card that nothing is done
  in: its shares show once this account voted or it closed, and its foot
  says "View original message to interact", or the votes and "Poll
  closed"; a click on it goes to the card.
- A sound file shows as a file's card with a note
  for its icon over a video's controls, on Discord's black at 40 % with
  rounded corners, without full screen. Until it plays they hold Play and
  "0:00"; Play plays it as a video. Its time is the core's
  (`Video::played_ms`), not a frame's, and why it stopped shows in place of
  its time, with Play to try again.
- A voice message (`playback.rs`) plays and pauses from its button; its
  waveform fills as it plays, and a press or a drag on it moves there
  (pausing while held); its time counts down. While the pointer is on it,
  or always with animations off, its speed and mute show; on the mute,
  the volume opens over it, an upright slider 120 px tall that the wheel
  turns 5 % a step, staying while the pointer is on either (a popover centred on the button that takes
  presses before the text under it). Pressing
  the slider takes the keys from the fields, once a press; while it's open, keys no
  field took turn it (Up and Down 5 %, Page Up and
  Page Down 20 %) or close it (Escape). The core plays it.
- An app's components: text in Discord's Markdown, with its custom emoji,
  beside a thumbnail (80 px at most) or a button, galleries and files, gaps
  and dividers, rows of buttons, each with its emoji, and menus, in a frame
  when they're in a container, with the colour's bar if it has one. A link button
  opens its page; one that asks its app does, and the message's other
  controls wait until the app answers; why one failed shows under them.
  A menu opens its dropdown under it (over it without
  room): its options with their emoji and descriptions, a search for
  members, roles and channels, a tick by those picked; a menu of one
  option sends the one clicked, one of several what changed when it
  closes, by a press outside or Escape.
- With `collapse_long` in `layout.toml`, a long message folds to its first
  lines with Show more. Rune measures the body as it is laid out (`crates/icebreak-rune-timeline/src/fold.rs`):
  one over fifteen lines tall is cut to twelve at the next frame, Show less once it
  is shown whole.
- On desktop a floating toolbar shows up to three frequent reactions,
  Add Reaction, Edit or Reply, Forward and More where available, each with
  its name in a tip. While Shift is held it also has every other action of the
  message's menu as an icon button, from the same list (`message_menu/bar.rs`):
  they stand left of the bar, or under it where the column is narrow, so what
  was there stays under the pointer. Delete is red and the last of them, and as
  with Shift anywhere asks nothing; Create Reminder and Apps open their choices
  in a menu. It shows as Shift goes down and hides as it's let go or the window
  loses the focus, except that capitals typed with the pointer left on a message
  don't show it until the pointer moves (`icebreak_rune_kit::message_shift`).
  A message with no toolbar, as where one may not write, has just these. More
  opens the same menu as a right click. The toolbar sits outside the text
  layout so moving the pointer cannot rewrap a message. Compact layouts
  keep the single More button and inline actions.
- A message's reaction chips (`reaction_chips.rs`) have Discord's sizes: 30 px
  tall, 4 apart, a 20 px emoji, a faint grey ground that lets what's behind
  through, and this account's own in the accent with an edge. They wrap onto
  as many lines as the width asks; after the last one, Discord's add
  button (34 by 30 px, a smiling face with a plus, its ground lit under the
  pointer) opens the reaction picker where a new reaction may be added. A click on one adds this account's
  reaction or takes it back, while hovering it shows who reacted in a
  tooltip above the chip that stays open as the pointer crosses into it
  and opens View Reactions on that reaction when clicked. What the channel allows comes from the core
  (`reacts_in`): where it allows none, as while timed out, a chip takes
  no click; where it allows only reactions already there, as without Add
  Reactions, the hover bar, the menu and the `+` key offer no new one.
- Right-clicking a message or choosing More opens a 222 px wide menu,
  which slides up to show whole and scrolls only when taller than the
  window. The message stays lit while its menu is open. Its actions include the
  four reactions used most, Add Reaction, View Reactions, Edit, Reply,
  Forward, Create Thread, Copy Text, Copy Selection, End Poll Now (asked about in the poll's card), Pin or
  Unpin, Bookmark, Create Reminder, Apps, Mark Unread, Copy Message Link, Speak,
  Delete, Report and Copy Message ID. A line parts its groups, whichever rows a
  message has: reacting, answering, the rest, Delete and Report, and the ID.
  A double left click selects a word and a triple left click selects a
  line of text. Dragging with the left button selects across messages,
  and the selection highlight shows over inline code.
  A right click on a link in its text adds Copy Link and Open Link, with
  the web address the link goes to, which a masked link's words don't say;
  a mention or one of Icebreak's own links adds none.
  View Reactions opens who reacted (`reactions.rs`): the reactions down
  the left, the most first, and the people with the one chosen, a page at
  a time as the list nears its end; one's own reaction, or as a moderator
  anyone's, comes off from its row.
  Forward opens Discord's dialog (`forward.rs`): the conversations the core
  finds, each a row with the person's or server's picture, its name, where
  it is and a box to tick (`icebreak-rune-kit`'s `places.rs`, which Share to
  draws its rows with too), up to five of them; under them the message
  quoted, the slowmode warning, and an optional message with Send beside it.
  The X, Escape and a press outside close it.
  Delete Message opens a centered confirmation with the author's avatar,
  name and message text. Long previews scroll above the action buttons.
  Escape and Cancel dismiss it. Shift-clicking Delete Message skips the
  confirmation.
- The keyboard steps through messages: Alt+Up from the
  composer lands on the newest, lit with its hover bar and a 3 px
  marigold edge down its left; the arrows, Page
  Up and Down, Home and End step; Enter (or the Menu key, or Shift+F10)
  opens its menu, A or + reacts, R replies, E edits, P pins or unpins,
  Delete or Backspace deletes, C copies, L copies its link,
  F forwards, T opens or starts its thread, U or Alt+Enter marks it
  unread, and Escape goes back to the composer. The message's menu shows
  these keys at its rows' ends, drawn muted as Slack's message menu shows its keys; the
  row whose key is pressed is chosen while no submenu has the keys. With Number keys for quick reactions on (Settings →
  Messages, `reaction_digits`, off by default), 1 to 4 add its quick
  reactions, numbered in their corners; where the layout types something else on the digits (Czech's
  ě, š, č, ř), the keys in their place do. A press anywhere but on the list takes the keys from the
  messages too.
- A message from someone this account blocked shows as "Blocked user"
  and "Blocked message." with Show it, as Discord's does, until asked; with
  blocked messages hidden in Settings, the core leaves them out.
  Messages from ignored accounts show as "Ignored message." with Show.
- A web link tells where it goes before it is followed. Hovering it, in a
  message, an embed's title or a description, shows within 0.15 s a tooltip
  with the real host as the network sees it (an internationalised name in
  punycode, with its Unicode form beside it only when each label keeps to one
  alphabet) and, for a masked link, its address cut to 90 characters
  (`link_tip.rs`, from `icebreak-core`'s `link_host.rs`). Two warnings, in the
  tooltip and in red in the question: the link's text reads as an address or
  a domain (`paypal.com`, `https://www.paypal.com/x`) whose registrable
  domain (by the Public Suffix List, so `www.`, subdomains, ports and a
  trailing dot don't count, and `alice.github.io` and `bob.github.io` are two
  sites) isn't the address's; and a host label mixes alphabets (Latin with
  Cyrillic or Greek, as in a Cyrillic "а" among Latin letters; Latin with
  Chinese, Japanese or Korean writing is allowed, as in Unicode's UTS 39
  "highly restrictive" profile). Words that merely mention a domain, a
  file name whose ending isn't a domain suffix (`file.txt`; `main.rs` and
  `readme.md` are Serbian and Moldovan, so they do warn), and a link whose
  text is its address make no warning. A masked link's id carries
  the domain its text shows (`icebreak:leave-as/DOMAIN/ADDRESS`, `LEAVE_AS`
  in `links.rs`) so the question can say so. A click opens the
  browser at once (`link_tip::open`); only a link with one of the two warnings
  asks first, in a dialog over the window: Go back, or Visit site. A bot's
  link button has the same tooltip, and warns when its label names another
  site.
  The text, and its embeds', is read once per message by the core's
  [Discord Markdown parser](../../crates/icebreak-text/src/discord_markdown/mod.rs)
  (Matrix's by `matrix_markdown.rs`, as the open room's network says by its
  `NetworkInfo.markup`) and laid out by `markdown.rs` and
  `rich_text.rs`: its blocks (headings, subtext, quotes, lists, fenced code)
  apart, and in each the inline styles as runs, with a table in its own
  sideways scroll (`message_table.rs`), a task's box read only, a swatch beside
  a colour's code, mentions of people, roles and
everyone on pills of their colour (a channel's and a notice's coloured text
in its colour alone),
links, and spoilers covered until clicked. A web address opens the browser; a
mention or a notice's name opens the person's card, and a role's mention
the role's card beside it (`crates/icebreak-rune-kit/src/info_cards.rs`):
the role in its colour, then who Icebreak has seen with it, each opening
their card over it, or "Loading..." until Discord answers; Escape or a
click outside closes their card first, then the role's. An emoji in a
message's text is a link too, and a click on it, or on a message's
sticker, opens its card under the pointer, or above it without room
(`crates/icebreak-rune-kit/src/emoji_card.rs`; what it says is worked out by
the core's `emoji_card`): the emoji or sticker at 48 px,
its name (Discord's [name](../discord/messages.md#emoji-names) for a Unicode
one) and what it is, and for one of a server's this account can reach
the server it's from, whose card asks Discord how many are online there
and what Discover says of it; a click on the server goes there. An emoji
of a server out of reach says "Invite-Only Server" and no more. A
sticker's card says what Discord's does: from this server or another of
this account's (with "Get Nitro to use it everywhere." without Nitro), as
the snapshot lists every server's stickers; else from the default pack it
is in, by name; else from a server "either invite-only or unavailable"
(Discord's client asks `GET /stickers/{id}` first; Icebreak doesn't). A Discord link this
account can follow stays in the app, as the network's `link` reads
it (a `LinkTarget`): an invite opens its Join dialog, an app's authorization, a gift and
an event their dialogs (see [dialogs](dialogs.md)), a server, channel or
message goes
there, and a person's opens their card.
