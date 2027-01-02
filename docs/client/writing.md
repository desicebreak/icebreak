# Writing

## Writing

The composer (`crates/icebreak-rune-composer/src/chrome/composer.rs`) shows, in a message
request's place, its Accept and Ignore; over the field, the reply's bar
with "@ On" or "@ Off" (whether the reply mentions its author) and its
cancel; in a channel this account may not write in, Discord's one bar
saying so; on the strip over it, why it can't send (timed out until a
time in the clock Settings chose, Discord disconnected) when it can't,
and in a build with Matrix why a Matrix room can't be written in (this
device not verified, or the room unencrypted and so read only). The
field writes the core's
draft for the open room, which
also tells the room this account is typing; its outline lightens while
it has the keys. Enter sends, Shift+Enter breaks the line, Up in an
empty composer edits the last message of one's own, Ctrl+E opens the
emoji picker, Ctrl+G the GIFs. In the composer, the edit, a thread's and a post's, and the searches, a
click with Shift held extends the selection and the field that took the
keys last, by any button, holds them alone.

On a phone (the compact layout), and on a touch screen whose composer is
narrower than 520 points, such as a tablet held upright
(`Window::phone_composer`), the row is the +, the field and the emoji
button, each 44 points. Once there is a draft, a staged file or a slash
command, a round Send button follows them, which sends and leaves the keyboard
up. GIFs, stickers, apps and the preview, buttons beside the field on the
desktop, are rows of the + menu. Return on the on-screen keyboard adds a line,
as Discord's phone app does, and the field grows to 144 points before it
scrolls. A hardware keyboard's Enter still sends, and Shift+Enter still adds a
line, also while the on-screen keyboard is up. The thread beside has the same
Send button, and an edit has Cancel and Save buttons in place of the words
about Escape and Enter. Sentences start with a capital in every field a message
is written in (`Window::message_input`), and in no other field.

When replying to a message with an attached image, the reply bar shows
an image icon in place of the reply arrow and keeps any caption.

Pasting one web address (`http://` or `https://`, nothing else on the
clipboard) over selected words turns them into a masked link, the words in
square brackets and the address after them in parentheses, in the composer
(also while editing a message), the thread beside's and a new thread's first
message, as Discord's composer does (`icebreak-core`'s `paste_link.rs`, hooked
by `clipboard::mask_paste`). A selection over more than one line, one that is
or holds an `http(s)://` address (Discord's markdown refuses such link text)
or only blank space is replaced as in any paste; blank space around the words
stays outside the brackets, and unpaired brackets in them are escaped. It is
one edit, so one undo brings the plain selection back.

The eye button (Preview formatting), by a composer with something written, shows its draft above
it, laid out as the timeline will show the message, by Discord's rules; it follows the typing and closes when the
draft empties. Enter sends the text as typed.

Typing with no field focused takes the text reported by the keyboard layout
into the composer. A dead key waits for the next key to produce text.

(In the Rune window the file dialog, the paste and the drops go through
Rune, not the root crate: see [the Rune window](rune.md), `dialogs.rs` and
`clipboard.rs`.)

Files go with the next message (`uploads.rs`) from the system's file
dialog (the + where nothing else can start, or the + menu's "Upload a
File"; Create Thread, Create Poll and Record Voice Message follow it where the room takes them,
then what plugins add, see [dialogs](dialogs.md)), from Ctrl+V in the
channel's composer, the thread beside's, the New Thread form's or a new
forum post's message (files
copied in a file manager, or a picture, which
`clipboard.rs` saves as `image.<extension>` in a
folder removed as Icebreak closes; text otherwise; files are looked for
even with ten waiting, so the core says why they can't go, and not where
files never go, the preview or a channel not to write in, which take the
text), or dropped on the
window (Rune's per-element file drops). Files over the thread
beside below its head go to the thread instead, and over the New Thread
form to its first message. A drag
shows Discord's card, "Upload to #general", and a drop that can't go whole
says why until Got It. They wait over the text as
cards across the composer's width (`uploads/tray.rs`), as many columns of at
least 340 points as it has room for; one file alone takes at most 1500, so its
text stays readable. Each has the picture at its own shape
(decoded off the window's thread to fit 240 px and let go with its file) or a
file's icon, either under the Spoiler cover once marked, the name, the type,
the size across and the size on disk, and its controls: Preview, which opens
the picture large over the window until a press or Escape (`uploads/shown.rs`),
Spoiler, Rename and Remove. A card with the row to itself names its controls;
a narrower one has icons with tooltips, under a finger on a line of their own
with the alt text. Rename turns the name into a field
until Enter or Escape; a name left empty is the file's own again. Where the
network keeps them (Discord), there is the spoiler button and a field for the
alt text, up to 1024 characters. What is typed goes to the core as it's typed
(`Action::EditStaged`), so it stays with its conversation's files. Past two
rows the cards scroll, so the messages above keep their room.

A message of one's own is edited in its row, tinted with
Discord's edit tint: the text becomes a field of its own there, with the
emoji button beside it and "escape to cancel • enter to save" under it,
both links. The room's draft and a reply being written stay as they
were. Starting an edit gives the field the keys and scrolls the row into
view. Message fields grow with their text up to half the available window
height. When text overflows, a scrollbar inside the field shows its position,
and the thumb, wheel or touchpad can scroll it. A wheel notch scrolls the
field over several frames, and small touchpad movements accumulate. The
field keeps vertical wheel input at its ends. Dragging a selection past the top or bottom edge
scrolls faster the farther the pointer moves, while extending the selection.
Enter saves (the core asks whether to delete a message emptied), and Escape cancels.

Over the field typed in last, `@` suggests people and roles
and `#` suggests channels. Typing any part of a name or username works,
regardless of case. Within each group, matches at the start of a name,
username or later word come first. For example, `@bo` finds Bob and
Status Bot before Rainbow. A `:name` word of two letters or more suggests
the emoji whose names hold it, a server's own first (`icebreak_core::emoji`),
each by the name it is written by and with a blank place until its picture
comes. Up and Down light one, Tab, Enter or a click takes it, Escape closes
them until the word is left.

Every name of a Unicode emoji is Discord's
([emoji names](../discord/messages.md#emoji-names)). A suggestion matches any of
an emoji's names, `:+1` or `:pinata` too, and is offered by the one Discord
shows, `:thumbsup:` or `:piñata:`. A skin tone's name, such as
`:thumbsup_tone2`, is suggested once it's typed in full.

Apps' commands (`commands.rs`):
`/` in a Discord channel opens the list of the commands that fit it over
the composer (or says they're coming, or that none match), each with its
app's icon (or its bot's picture) and name, eight rows in view and the rest a wheel away (only
the rows near the view are built; Up and Down scroll it to keep the lit
one in view); one taken, or its whole name and a space typed, shows
its options as pills over the text, which writes the focused one, and the
list offers that option's values. Tab and Shift+Tab move between the
pills, a click takes one (a file's opens the file dialog), Enter runs the
command (or asks for a file option's file), Escape closes the list and
then the command (at once where no list shows, emptying the composer),
and Backspace in the empty first option puts the
command's name back. What they show and do is the core's: the draft carries the query and each option's
text, and `Action::Send` runs the command.

Where the room has apps' commands, the composer's last button, Apps, opens
a launcher (`app_launcher.rs`) sized and placed as the expression picker is:
a search of the commands' names over each app's icon and name with its slash
commands under it (only the rows near the view are built). Until the
commands come it says they're loading, or why they didn't with Try again;
it also says when there are none or none match. A click, or Enter in the
search for the first row, has the composer write that command, by its id and
subcommand, as two apps may share a name. Nothing written is lost: a message
the composer held comes back once the command is sent or closed (or its
name, put back with Backspace, is erased), which the launcher says. With a
command being written, choosing the same one keeps it, and choosing another
drops what its options hold, which the launcher says first. Escape, the
button or a click outside closes it.

Rune reserves a line for typing above the composer so the input stays put.
Its desktop expression picker opens 8 px above the input with its right edge
inset 24 px. Reactions, status and compact layouts use a centered picker.

In a Discord room the desktop expression picker is 498 by 486 px. Its left
edge drags it wider, up to 80 px from the window's left (`picker/width.rs`);
the width is kept as `picker_width` in `layout.toml`, and a double click on the
edge gives it 498 px again. More tiles fit a wider one, and they fill it. GIFs,
Stickers and Emoji share a 44 px search field. Reactions and status open
only Emoji in a 408 by 432 px panel. Both sizes shrink to fit the window.

In a server's room the emoji tab starts with "Top Emojis in" and the
server's name, the server's most used custom emoji, but for a status. Then
come account Favorites and Frequently Used, then
server emoji and Discord's eight categories of Unicode emoji, in its order:
People, Nature, Food, Activities, Travel, Objects, Symbols and Flags. For reactions it uses the
account's reaction history. The 48 px rail jumps to each group, and marks
the section at the top of the view; the Unicode groups have icons there.
The standalone regional indicators are among Symbols. The Unicode
rows share one virtual list, so scrolling into a group builds just the
nearby rows. A section's head folds it until the window closes; a search looks
in folded ones too. Search accepts glyphs and names. An emoji
newer than the bundled Twemoji is listed only where the system's emoji font
draws it (`crates/icebreak-rune-kit/src/emoji_fonts.rs`), so no tile is an
empty box. Unavailable
server emoji have a lock and cannot be picked.

Hovering over a tile shows it in the footer and reveals a star. Until one
is pointed at, the composer's picker shows the first there; a sticker's
footer names its server, with its picture at the end. A star changes Favorites without picking the item. Icebreak keeps the
account's original name or custom emoji ID when removing a favorite.
Picking an emoji inserts it, reacts or sets the status emoji, then closes
the picker. Shift-click keeps the picker open for another insertion or
reaction. Closing clears the emoji search.

No tab shows a picture loading in. A desktop holds every custom emoji (up to
6000) and sticker (2500) of the account decoded from the start, and the first
frame of every favorite GIF and of the home's cards; they stay as the picker
closes, packed until a row draws them ([memory](../memory.md#with-enough-of-it)). Beyond those, on a phone, and in a GIF search, a tab asks for the
pictures of the rows on screen first, then of three screens below and two
above, and asks again as the rows change (`picker/rows.rs`). Past 2000 emoji
and stickers (400 on a phone) that aren't among those held, the ones far from
the rows on screen go. A tile whose picture isn't there yet is blank; an
emoji or sticker that can't be had shows its name, and a GIF isn't listed.

Only the pictures in view move, each at the pace its file gives. `picker/playing.rs`
tells from where the list is, in the frame that scrolls it, which are in view
and which are near, and those near have their next two frames ready. A tile
holds its picture's Rune handle and frames go into that, so neither a frame nor
a scroll builds the picker again
([how pictures play](rune.md#how-animated-pictures-play)).

The GIFs tab shows Favorites, Trending GIFs and Klipy categories in
cards at least 230 px wide and 110 high. Search results and favorites go in
columns at least 180 px wide and 12 px apart, each GIF as tall as its shape
makes it (up to twice its width, past which it's cropped) and in the shortest
column (`picker/masonry.rs`), with a star at the corner of the one pointed at.
They're built in bands of 100 px, each with the GIFs that start in it.
A favorite is held 240 px wide; near the screen a GIF is decoded at the pixels
its tile takes, up to two to a point, and the smaller one shows until then.
Each view and each search starts at its top.
Resting 120 ms on a category's card, or on Trending GIFs, searches for it, and
loads its first 24 pictures, before the click. Other terms to try show below
the results. Back returns to the categories. Picking a GIF or an available sticker
sends it and closes the picker. Shift-click inserts a GIF link into the
draft. Stickers are grouped by collection in
96 px tiles with the same rail and hover controls as emoji. GIF preview
loads run eight at a time, four on a phone: the tiles on screen now first,
a tall one that starts above it too, then the nearest, with the order taken
anew at each scroll. The favorites decoded at a start to be held take the
turns no tile waits for, three at a time. A video's
frame times are read from its packets, so that only its first picture is
decoded before it shows. Scrolling past a tile or closing the picker cancels
its waiting work, including a favourite waiting for a thumbnail encoder.
Downloads already started may finish, and obsolete results are discarded.

Over the composer is a 16 px strip of the chat's own ground,
laid out as Discord's in a text channel, whose 24 px strip fills the 24 px
between the last message and the box; here the list's 8 px tail is part
of those 24 px. The list ends above the strip, so
nothing in it ever lies over a message, and it is there whether anyone
types or not, so nothing moves as its line comes and goes. On its left is
who else is typing, or why this account can't send when it can't. The
typing line has three dots under the avatars, 24 px from the chat's edge,
that pulse in turn as Discord's do (each from 80% and a third of the text
colour to full and back in the first half of its 1.2 s), drawn at twenty frames a second while they show; then, where the
messages' text starts, the core's `typing_line` in 12 px, the names
semibold in the text colour and the rest medium in the secondary one:
"**Sam** is typing...", "**Sam** and **Riley** are typing...", "**A**,
**B** and **C** are typing...", then "**Several people** are typing...".
One to three names too long for the strip give "**Multiple people** are
typing...". While nobody types there are no dots
and no frames are asked for; while moving pictures don't play
the dots stand full and still.

On the strip's right, wherever the channel has a slowmode
(`ChatRoom::slowmode`), Discord's note by a stopwatch: "Slowmode Immune"
for an account that may bypass it (`ChatRoom::slowed` is false), the wait
left as "0:42" after a message of its own, else "Slowmode is enabled.",
with "Slowmode is enabled. Members can send one message every 30
seconds." in its tooltip. The wait is the client's guess, as Discord's:
the slowmode plus 100 ms from when a message or sticker of its own went
(`AppState::slowmode_until`). A message or sticker sent during it isn't
sent: the draft stays, and the note turns red for a second
(`AppState::slowmode_held`). While the wait counts down the window ticks
each second.

Under a message of one's own that didn't go: "Uploading... N%" with a
bar while its files upload to Discord and "Processing..." once they are
up ("Sending..." with Cancel on Matrix), "Not sent yet" while the
connection is down, "Not sent" with Retry; under an answer only this
account sees, "Only you can see this · Dismiss message".

Rows are built only near the view; once built, the rows keep their real heights. While earlier
messages are read, the message at the view's top stays where it is as
rows change height, new messages come, or the oldest go; sending goes
back to the newest message.

## Apps' forms and commands

An app's form shows over
the dimmed window: its title, then its parts in order (Markdown to read,
a line or a paragraph to write, a select menu with its dropdown, radio
buttons, checkboxes, a checkbox of its own, files to upload with Choose
files and each file's Remove, or a note for a part Icebreak can't fill),
why it failed, and Cancel and Submit ("Submitting…" while Discord
answers). Escape, Cancel or a click outside closes it. What it holds is
the core's; the window keeps only the paragraphs' editors and the text to
read laid out, and lets go of them as it closes.

A message's menu has Apps after Pin Message where the room's apps have
message commands: a submenu of them by name with their app's under it,
the chosen one run on the message. The menu asks for the room's command
index as it opens, and is built again with its Apps once the index comes.
