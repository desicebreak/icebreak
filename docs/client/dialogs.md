# Dialogs

Over the dimmed window, in the dialog frame; Escape or a
click outside closes
each, and what each lists or makes is the core's. The frame stays 24 px
inside the window each way, and a dialog built of parts
scrolls them when the window is shorter than they are. On a phone they are
narrowed to the window or take the page
([Compact layout](rune.md#compact-layout)).

- The account's popover, from the account card's picture
  or name: the account
  as Discord's own card shows it (the Discord account's `profile` in the core's `AccountState`, asked for
  as it opens, its card made while the popover shows and let go as it
  closes): the banner's picture, else its colour, the theme's, or with
  neither the avatar's own colour, the avatar with its decoration and
  status, the name in its style with the server tag, and the badges; then
  the custom status, then live Rich Presence cards: the application's large
  picture with its small badge, name, details and state. A game's elapsed
  clock is green beside a controller and updates each second without
  rebuilding the view; music with start and end times shows a progress bar.
  Activity changes refresh these cards while the menu stays open, without
  another profile request. Their artwork is requested only while open;
  the plain detected game remains a fallback when no rich activity exists.
  The menu scrolls when its cards and actions exceed the window's height.
  Its 40 px rows follow: Edit Profile, the Discord status (its row shows the
  four to choose), Set or Change custom status, Switch Accounts, Copy User ID
  and User Settings. Switch Accounts shows once a Discord account is linked:
  with the pointer on its row, a 220 px list opens beside the card (beside the card's second group), each linked account with its
  picture and username (the Discord account's `saved` in the core's `AccountState`) and a tick on the one
  in use, then Manage Accounts; choosing one switches to it
 . Pressing the row itself opens Manage
  Accounts, as Discord's client does.
- Manage Accounts (`crates/icebreak-rune-settings/src/accounts.rs`), from that list or the row
  (`manage_accounts` in the core's state), under "Switch accounts, sign in,
  sign out, go wild.": a 64 px card for each linked account with its picture,
  username and "Active account" under the one in use, Switch on the others,
  and a button for its menu, which opens under the card with Log out alone.
  "Add an account" swaps the accounts for Add Account's step: "Logging in to
  another account will let you easily switch between accounts on this
  device." over the sign-in screen's linking steps (the
  warning, the QR code, the token's field) with Back; once another account is
  linked the step ends. The words are Discord's client's. Escape closes the
  menu, then the step, then the dialog; closing stops any linking and lets go
  of the token pasted.
- Set a custom status: an emoji from the picker (opened over
  the dialog, beside its button; its badge takes it off), the words, and
  Clear After; it starts from the status set, and Save, Clear status and
  Cancel go to the core, which says while it saves and why it couldn't.
- The quick switcher (`crates/icebreak-rune-nav/src/switcher.rs`), from Ctrl+K wherever the keys are
  (the key in K's place where the layout has no Latin letters, as every
  shortcut's letter the window takes):
  the core's `switcher_places` for what's typed (Previous channels while
  nothing is), each with its picture or channel icon, where it is and its
  mentions; Up, Down and Tab move to the place Enter goes to.
- New message, from the DM list's pencil: the people the core finds for
  what's typed, each with Message, and what the search came to.
- Create a Poll, from the composer's + menu: the question with its count,
  the answers each with an emoji from the picker and a bin, Add another
  answer, the duration, Allow Multiple Answers, what's too long, and Post.

The dialogs a server's and a channel's menus lead to are
`crates/icebreak-rune-server-admin/src/server_dialogs/`.

An opening one's field takes the keys, else nothing under it does, and
Escape closes it.

- Invite: "Invite friends to" the server and the channel the link lands
  people in; the account's Discord friends under a search, each with
  Invite, which sends them the link in their DM and then says Sent
  (`invite_friends.rs`); the link with Copy (Copied once copied), how long
  it lasts and how often it works, and why it couldn't be made or sent.
  Edit invite link opens Expire after and Max number of uses, starting
  from the link's, for Generate a new link.
- Join a Server, from the rail's button or a clicked invite link: the
  field (Join's alone; Enter finds the invite), the server once found
  with its icon and who is online, whether it is looking the invite up or
  the account is in the server already, and Find Invite, Join in Browser
  or Open Server; Join in Browser goes through the core to the browser.
- Create channel (Text, Voice or Forum, and Announcement or Stage in a
  community server) and Create category, in the server or the category the
  menu was for, each with a Private switch that starts on in a private
  category; Duplicate channel with its name to change,
  and Delete channel or category in red, which Delete Channel in the
  channel's settings opens too; Enter does what the button does, and the
  core says while it saves and why it couldn't.
- Leave a server or group, in red: a group's offers to leave without
  notifying its other members; Enter leaves.
- Edit Group, from a Discord group DM's menu, its icon and name in the
  header, or Edit Group in a notice of its name or icon: Discord's dialog,
  its 120 px icon with a pencil, which picks a new one, Remove Icon under
  it while there is one, and the name's field, empty with the members'
  names suggested for a group without a name of its own. Save waits for a
  change and sends only what changed; the core says while it reads the
  picture or saves and why it couldn't, and closes it once saved.
  Closing it (Cancel, Escape or a click outside) with changes unsaved asks
  first, over it, as Discord's does: Discard, or Keep Editing.
- Create Event, from a server's dropdown or under its Events: where (a voice
  channel, or somewhere else), a name, start and end, each a day and a time
  typed, and a description, with the time it makes in words under the fields
  (see [servers](../discord/servers.md#the-server-header-events-and-private-channels)).
- Privacy settings, from a server's menu or header: the server's name and
  Discord's four switches (Direct Messages, Message requests, Share my
  activity, Activity joining), each saved as it flips; Message requests is
  off and locked while Direct Messages is, the switches wait while one
  saves, and a failed save puts the switch back with why. Done closes it.

A clicked event, gift or authorization link opens its dialog
(`crates/icebreak-rune-composer/src/link_dialogs.rs`), saying what the core's `event_prompt`, `gift_prompt`
and `oauth_prompt` say. Each has its title
with a close button, what it found on the sunken ground, how it goes, why
it couldn't, and Close, or Cancel beside its main button.

- An event: its name, when and where it is, who made it and how many are
  interested, what it says, and Interested or Remove interest.
- A gift: what it grants, its plan and who sent it, and Redeem Gift, or
  Open in Browser for one only Discord redeems.
- An application's authorization: the application with its picture, in
  red what of it can take over the account or a server, what it asks
  for, the server it's added to (a list to choose from, or the one its
  link names), the address Discord sends on to with Copy where Icebreak
  won't open it, and Authorize.

## Report Message

A message's Report Message opens a dialog that shows Discord's report menu
one page at a time (`crates/icebreak-rune-timeline/src/report/`): the page's
title and words, its elements (the message, checkboxes, a dropdown, text
fields with their limit, links, a number to text, the choices taken so far),
its choices with a chevron, then Back, Cancel and the page's Next, Submit
Report or Done. A tall page scrolls between the title and the buttons. While
the menu loads or a report goes, the dialog says so; a failure shows its
reason with Retry. Escape closes an open dropdown, then the dialog, as
Cancel and a click outside do. See
[reporting a message](../discord/messages.md#reporting-a-message).

## Errors

What went wrong shows in a dialog over everything (`problems::dialog` in
`icebreak-rune-settings`), with a warning sign, one error at a time: a call's
(`VoiceState::error`), an action's (`AppState::show_error`), then Discord no
longer reconnecting, with Link Discord where that's the way back. Okay, Escape
or a click beside it closes it, and the next takes its place. It's said
nowhere else: the call's dock and the conversation don't repeat it. Discord,
or the backend (`AppState::show_stopped`), stays disconnected after its dialog
closes, so a banner over the conversation then says so, and commands that fail
meanwhile don't open the dialog again. The preview has no connection to lose
and says nothing.

`AppState::show_news` is for what isn't an error ("Message forwarded."),
which is a banner. An error in a dialog or panel that's already open, such as
a refused invite or a list that didn't load, stays there, with the same sign
(`form::error` in the kit). The sign-in screen says its own.
