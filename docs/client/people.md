# People and sign-in

## People

A person's row is built from their face (avatar, decoration,
presence), their name in its style, and a line under it. The
member list and the DMs build on it. Presence sits above decorations.
Online is a solid dot, idle a crescent, Do Not Disturb a minus sign,
offline a ring, and mobile-only a phone.

- In a channel or group DM, the member list opens beside the chat at
  1100 logical pixels or wider. Below that width it starts closed. The
  header button opens it over the chat and closes it again. Resizing
  keeps the choice and moves an open list between those two positions.
- The member list (`crates/icebreak-rune-people/src/members.rs`) shows role groups with
  their counts, the offline section, each member's decoration, nameplate,
  display name colours, server tag, role icon, the owner's crown ("Server Owner", or "Group Owner" in a
  group DM), boosting gem, timeout clock
  and activity line. A custom status with words takes that line; otherwise a
  game being played shows as a green controller and its name, an emoji-only
  status after it; without a game, music shows behind a green note, and a
  stream or something watched behind a green screen. Role gradients take priority over display name colours.
  Appearance controls decorations, nameplates, tags and colour treatments.
  The window requests stills for visible members and asks for moving
  collectibles on hover when animation is enabled.
  Above the roster, Activity shows three cards with a member (in their role's
  colour while the list has them), title, time, streak and artwork. A live presence image takes priority over the feed thumbnail.
  Select a card to open the profile. The eye saves card visibility across
  restarts. The arrow expands the feed in a scrollable area that leaves
  room for the member list. Placeholder rows reserve space while members
  load. A note reports a failure or an empty
  roster. A Discord server channel's list is sized to everyone in it, a
  line for each row of Discord's list (`AppState::member_rows`), with a
  placeholder row (a face's circle and a name's bar; a circle in a grid or
  the collapsed strip) for each row Discord hasn't sent; 50 ms after it
  stops scrolling it tells the core the rows in view, and Discord sends
  their ranges (see `docs/discord/messages.md`). In the list layout, visible arrivals and departures fade as the
  roster changes (Discord's list has no such fade). Someone who left
  keeps their row's place while it fades out, and the rows under it move
  up once it's gone, so no row slides under a fading one. Online and Do
  Not Disturb dots transition in colour and shape. Hidden (its toggle off, a thread or search in its place), the
  list keeps no lines, cards or pictures and builds none as the roster
  changes; shown again, it's built as the roster is then.
- A DM's row shows the person's face (or for a group DM
  without a custom icon, Discord's coloured group-people placeholder for two
  members or two overlapping circular member avatars with a cutout for more, and
  an online dot while any other member is online), styled name and server
  tag (OFFICIAL on Discord's own), the voice channel they're in (a click
  goes to it, in its server) or what they're up to, a group's members, and its
  nameplate under the pointer or while open, filling the row to its edges and
  6 px corners. At rest every name and the line under it is the same muted
  grey, a muted DM's too; its person's name colours show with the nameplate.
  A new DM offers Wave, which sends 👋.
- A right click on a member, a DM or a message's author opens the person's
  menu, built from the core's `person_choices`:
  Profile, Mention, Message, Call, Add Note,
  the friend and block choices, Mute, Timeout, Kick and Ban by name, Pin,
  and Copy ID, each row with its icon (one icon for a
  choice in every menu that offers it). Roles, Invite to Server, Mute and Apps open submenus built
  as the menu opens: the server's roles this account may give or take
  (ticked where held, each tick sent at once with the menu kept open), the
  servers to invite them to, how long to mute their DM, and the open
  room's user commands with their apps' names, which the menu's opening
  asks the core to fetch. A choice that asks first (remove friend, block, kick, ban,
  timeout and its length, a nickname, a note) opens the person dialog,
  with its options, field and "Don't ask again", and sends the
  answer to the core.
- Profiles (`crates/icebreak-rune-people/src/profile.rs`, `profile_look.rs`): what a profile shows is worked out once
  each time the core's view of it changes (its theme's inks, the status's
  bubble, activities, the bio laid out, the mutual line, the tabs). The
  card shows the banner (moving
  ones play; without one, the theme's first colour, the accent, or the avatar's dominant colour,
  in that order: `Window::banner_ground`), the avatar on its ring with its decoration and presence, the
  status's bubble, Add Friend or Friends and More over it, the
  name drawn once in its style (on the card, a click on it opens the full
  profile, as the avatar does), the username, pronouns and server tag,
  the plain name and the username line selectable, to copy (Ctrl+C copies, and a press on them clears the timeline's selection),
  badges twelve to a row (beside the username, up to six on the floating
  card and any number in the DM's panel; more on the floating card go
  under the name, 2 px below it; their tooltips after half a second's
  rest; a
  badge that levels up has Discord's card, its level's picture over the
  kind, the level and the progress), the activities with their times (on the
  floating card each with Discord's more menu: View All Activity opens the
  full profile on Activity, and one's own game's Manage Privacy opens Game
  Activity's settings; someone else's with their Rich Presence buttons
  after Watch, small plain actions whose click sends
  `Action::OpenActivityButton`: the core answers with
  `Effect::AskToOpen`, the "Leaving Icebreak" question, always asked
  here as nothing shows the address before the click), the mutual line
  (which opens the full profile on its tab; with no
  mutual friend it leads with the first three mutual servers' icons, 16 px
  and overlapping, then the servers' count), the bio cut to three lines
  with View full bio, the roles, the connections when Appearance's "Show
  connections on profile cards" is on (`Prefs.card_connections`, the
  floating card only, drawn by the full profile's `connections`), and a box
  that messages them. Right-click an avatar on a profile card or click it
  in the full profile to open it in the image viewer. The full
  profile fills the window but 48 px around it, up to 1600 by 1200 px, and
  has the card down its whole left, 38% of it and up to 480 px wide, on the
  person's own colours (`profile_theme.rs`), with the status in a bubble and
  the buttons on one line under the name: Message, or Add Friend to a
  stranger, over the room left by square ones, each an icon with a tip, for
  Start Call, Invite to Server, the friend nickname and Mute
  (`profile_tools.rs`), the friendship, Block and More, which opens the
  person's menu, those on offer; where they don't fit beside the main button
  they go on under it, and a friend request has a line of its own. Then come
  Member Since, Friends Since, the roles, connections
  and the note (saved on Enter, and as the profile closes, grows or goes
  to another person; Escape puts back what was kept), and its tabs on the
  right: Board, Activity (the voice card of the call they're in first, what
  they're doing, then recent activity; the card on the left leaves these to it) and
  Wishlist. Under each tab's page is what's shared: Mutual Friends (with a
  search over more than eight) and Mutual Servers, in as many columns as fit,
  up to four, and under the Board what they're doing too. The mutual line of a
  floating card opens the full profile with those first. A phone's full
  profile keeps the mutual line and has a tab for each instead. The Board and
  Activity take up to three columns, and a board's list of games shows two
  lines of covers before Show more (a server clicked shows its card over the profile:
  its banner and icon, name, members and
  channels, their nickname there, and Go to server; clicking its icon
  opens it in the image viewer), the tab settled as
  the profile opens or goes to another person, so a Board that comes with
  Discord's answer doesn't take over, rows the shape of
  what's coming while Discord hasn't said, and Discord's words while a tab is empty. A mutual tab
  asks only for the pictures of the rows its scroll shows (`rows_shown`). A one-to-one DM has their
  profile in a panel beside it (`profile_panel.rs`), 320 to 440 px wide by
  the window's width, with what the DM list knows of them at first. Under the
  name, badges (all of them) and mutual line are the bio (3, 8 or 16 lines by
  the window's height, then View full bio), Member Since beside Friends Since,
  all they're doing, the last four
  things they did, Game Collection (the games on their board, each once) and
  Wishlist as one row of pictures each, with "+N" for what doesn't fit and a
  press opening that tab, the roles,
  connections and the note. Nothing shows for what they don't have. View Full
  Profile stays at its foot, a 40 px button; the full profile opens with what
  the panel has. The header's profile button shows or hides the panel, kept as
  `profile_panel` in `layout.toml`; until it's pressed, the panel shows in a
  window 1100 px wide or more. A phone's button opens the full profile.
  The floating card and the panel lie on the profile's own two colours
  (`profile_theme.rs`), edged with them: each covered 60% with black, or white
  on a light theme, and further if the theme's text doesn't read on it, its
  fainter words lifted towards the text. The full
  profile keeps the theme's ground.
  A private profile (not this account's own) has a "Private Profile" bar with
  a lock, 32 px, over its banner on both, and a note that some of it is
  hidden, which to a stranger adds that a friend would see more
  (`profile_private.rs`); a phone's page and the full profile have both in
  the column. Activities' times and a song's bar
  move each second as they're drawn. A profile's effect
  lies over the card, the docked one and the full
  profile's left: its still at rest, and while the pointer is on the card
  and moving pictures play, its layers each from its start for its
  duration, again after its delay when it loops, until the last that
  doesn't loop ends. Its clock asks for a tick only when a layer shows or
  goes, and its layers are only asked for under the pointer. A profile's
  frame lies
  round the card, 12 px past its sides, and the full profile's, 16 px past
  them with its top staple 8 px lower and none at the foot, in a window
  over 785 px tall; the docked card has none. Settings' cosmetics switches
  turn each off.
- A server tag on a message or a profile card (`crates/icebreak-rune-kit/src/chrome/tag_card.rs`) opens a
  card about its server beside it, 300 px
  wide: the server's icon, name and tag at once where this account is in
  it, then what `GET /guilds/{id}/profile` says (a banner or its colour
  across the top, online and members, "Est." and the month, the
  description, its words as pills), Discord's words for a private
  or unknown server with a retry, and Go to Server, which goes there.
  Escape or a click outside closes it. See
  [server tags](../discord/people.md#profiles).
- The profile editor (`profile/editor/`: the card, its menus, the colours
  and the styles column each a file)
  opens from one's own card and full profile (Edit
  Profile), from Settings, which close under it, and from a server's Edit
  server profile and one's own member menu. Its card is a profile view of what's written over what Discord
  has, drawn with the card's own
  parts (a moving banner plays; with no banner, accent or theme, the
  avatar's colour lies behind it) and made again only when the core's
  editor changes; a picture
  just chosen shows from the core's preview of it. Each text is edited in
  place: the name and pronouns turn into fields when clicked, the bio into
  a plain text box of its own (Enter breaks a line) with what's left of
  Discord's 190 characters (or of the bio's own length, where Discord
  already holds a longer one; a custom emoji counts as its `:name:`), and a click on the card that nothing on it
  takes ends the editing; the avatar and banner offer Change and Remove
  (Reset in a server) once there's one to remove, else open the file
  dialog, and without Nitro the main banner opens its colour, with
  swatches and "Not a colour". The main profile has the server tag's
  picker under the name, Message, the shop and More (Copy User ID), the
  custom status's thought (which opens its dialog), Connections and the
  note; down its left what it wears (`Main Profile`), which Hide Styles
  folds away, with the account's nameplate on its tile (still, the avatar
  and name over it), the avatar and banner tiles, the theme's two colours
  (Nitro) as handles that open their pickers (saturation across and brightness down a
  square of the hue, the hues under it, and the code, each following the
  others), the effect worn as its still
  over a little card, and the shop's for the rest; with Nitro the
  Display Name Style tile opens its window (`crates/icebreak-rune-people/src/name_style.rs`):
  the fonts' tiles (each one's name
  over it under the pointer), the effects' (each name drawn in the
  effect), and the colours: the effect's presets (gummy's as stripes),
  one's own colour on the eyedropper's pad, or for a gradient and a prism
  a bar with a handle for each colour, each opening the pad (the same pad as a theme colour's) over the row; beside them how
  it looks on the card, a message (its name plain, in the style's font)
  and a member row, those two in Discord's light mode or dark, and the
  note. Surprise Me picks at random; Apply, once something changed, hands
  the style to the core with the other edits, and a click on the dim
  closes it. Escape closes the pad, then the window. The main profile
  shows its Board, Activity and Wishlist tabs where the card is 880 px or
  wider, in the editor's words ("Your Widgets", "N Items", "Current
  activity", that adding more from Icebreak is coming soon, and the board's
  note while the profile loads or after it failed to). A server's has what it edits over its banner and Nitro's offer
  over what takes it. Once something changed the
  unsaved-changes bar offers Reset and Save Changes, which waits while a text is
  too long or a picture is read. Escape ends the editing, closes what's
  open, then the editor.
- The friends list (`crates/icebreak-rune-people/src/friends.rs`, Pending in
  `crates/icebreak-rune-people/src/pending.rs`) opens on the Online tab when Discord starts on
  the DM home. It can also be opened from Friends in the sidebar. The
  header spans the list and Active Now, which makes way for the inbox in a
  window with no room for both. Online and All filter the roster.
  Add Friend replaces the list and hides Active Now. While friend requests
  wait, a Pending tab counts the incoming ones; without it, Pending is in
  the menu on the Friends title, beside Blocked. Pending lists the friend
  requests received, those sent, and spam folded away, in the friends' rows
  with round Accept and Ignore or Cancel buttons, filtered by the same search.
  A new group DM is on the right. Narrow layouts use an icon for Add
  Friend, and icons on the right for Blocked and Pending.

  A search box and result count sit above the 62 px rows. Each row shows
  a name, avatar, presence and status. Click the row or message button to
  open a DM. Right-click or choose More for the person's menu. The list
  filters once per view and shares the same matching indices for row keys,
  visible rows and avatar requests. Windows wider than 1200 px show Active
  Now in a column below the header, 30% of the page width bounded to
  360–420 px. It groups friends together in a
  voice channel, in one game party, or each doing something Discord can
  name, a card each, made as Discord's `NowPlayingViewStore` makes them,
  only while the list shows and has that room (narrower, none are made,
  timed or fetched for; the Add Friend page has none); a card's head
  and its activity's rows open its person's menu by either button, a face
  on a row that person's, and a voice channel's row the channel. Its column
  lies on the conversation's ground, as the member list does, and takes a
  theme's art or glass for the members surface rather than hiding it, each
  card 12 px round with a lighter head, the person's status dot on their
  avatar, no rules between rows, rows at least 83 px tall and a game's
  icon 24 px.
- Message Requests, from its row in the sidebar
  (`crates/icebreak-rune-people/src/requests.rs`): its header has the tabs
  Requests and Spam with how many each holds, over the same search and rows.
  A row shows the latest message, which opens the conversation, with its time
  today on the clock Settings choose, else its day, and Accept and Ignore. The
  sidebar's row counts the requests, spam left out.
- Add Friend's page, on the friends list, and its dialog, anywhere else
  one is asked for, send a request by username and say how it went (Send
  Friend Request, in the same box as the field on the page, "Sent {name} a
  friend request." or Discord's words).
- Menus opened by a button rather than a right click open where it was
  pressed.
- Escape closes a dialog whose field has the keys (Add Friend, a person's
  question, Forward), as the field alone would only let go of them.

## Sign-in

Without a saved account the window opens on the sign-in screen
(`crates/icebreak-rune-settings/src/signin.rs`): on the
left the network's sign-in, on the right "Just looking?" with the preview.
It starts on a saved account when the core can restore one (a Discord
login without Matrix, Matrix's `active.toml` with it), so no notice shows
for one it can't. Until a network is picked, it offers the first the build
registered: Matrix on the desktop, Discord on a phone. While that account is restored the window shows only
the core's notice ("Connecting to Discord..."), not the card: the card
would show for a moment at each start, and its
text, at sizes the workspace doesn't use, would stay in the renderer's
glyph cache. The card shows if the restore fails.

- Each network says how it adds an account as data, its `SignInFlow`
  (`icebreak_protocol::backend`): an intro, a warning, its ways in (a form of
  fields, a QR code, a pasted token) and their words, which the screen draws
  with its own widgets. Where the build signs in to more than one network,
  a button per network above the intro picks the one shown
  (`Action::AddAccount`). Every way in sends its answers to the core
  (`Action::SignInAnswer`): with no account yet they start the backend for
  that network's session, which signs in and reports each step
  (`SignInProgress`); beside accounts already signed in, a network that
  can (Discord) gets them as `AccountCommand::SignIn`. The core keeps the
  step as the account's `sign_in` phase, and stopping (`CancelSignIn`) stops
  the session's sign-in, or the backend that ran only for it.
- Discord: the form takes an email address or phone number and a password
  ([Signing in with a password](../discord/sign-in.md)), with a line on what
  Discord may do about it and "Forgot your password?", which opens the
  browser. While it is checked the form stays with its button busy and Cancel.
  A code Discord asks for gets its own panel: the field, Verify, "Resend Code"
  for a texted one, the other ways it takes, and Cancel; the password isn't
  asked again. "Show the code" asks for a code, and the screen shows it (drawn
  once per code, whole pixels per module), who scanned it, the captcha's
  notice with "Open it again", or the error with "Try again"; a code that
  expires makes way for a new one. "Use a token" opens the field instead;
  Link checks it with Discord. Under the buttons, a note says a pasted token
  can make Discord sign its app out, and that the QR code is the safe way.
  Without a keyring, the panel offers to keep the login in a file, which
  sends the answers again; after a password it shows the form again, to type
  the password once more. After unlinking or signing out of the last
  account when it was a pasted token's (the account's `session_kept` in the
  core's `AccountState`), the panel says Icebreak forgot the login and that
  the app a pasted token came from is still signed in, until signing in
  starts again. In the compact layout
  (`crates/icebreak-rune-settings/src/signin_compact.rs`) the screen is one
  scrolling column under the safe area, its fields and buttons at least 44
  points tall, and the form comes first, then a token's field and Link: a
  phone can't scan its own screen, so the code, still there, is for another
  device. Each field is one line there: the on-screen keyboard's key reads
  Next and moves to the following field, and Go on the last field and the
  token's, which sends. The safe area and the keyboard are outside what
  scrolls, so nothing slides under the status bar and a focused field is brought
  above the keyboard, whole. The warning and the notes
  are the same words; "Just looking?" and its button follow. A refused token
  stays to fix. A linked account starts the workspace. Manage Accounts' "Add
  an account" and Settings' Discord page show the same panel over the
  workspace (see [Dialogs](dialogs.md)).
- Matrix: the homeserver (starting at matrix.org), Matrix ID and password,
  and Sign in; the password is let go once it's sent. There is no sign-in
  through a browser (SSO), on any platform. "Retry saved session"
  shows when there's one to retry. Until this device is verified, a banner
  over the timeline (`crates/icebreak-rune-settings/src/verify.rs`) takes a
  recovery key ("Recover") or checks again after verifying from another
  device.
- Fluxer: the instance (starting at the official one), email or username and
  password, and a code where the account asks for one. It stays signed in
  until signing out ([Signing in to a Fluxer
  instance](../fluxer/authentication.md)).
- A phone's keyboard capitalises and corrects nothing in an address, a
  username or a Matrix ID.
- What's typed is kept per network and answer
  (`crates/icebreak-rune-kit/src/ui/signin.rs`). The secrets (token,
  password, recovery key) are overwritten as they go: once used, when an
  account signs in, the preview opens or Manage Accounts closes. They never
  show in a log line of the screen or what's typed.
- Discord's two-factor prompt (`crates/icebreak-rune-settings/src/mfa.rs`):
  for a request Discord holds back, with an authenticator's code, a text,
  the password or a backup code, the warning before a backup code and its
  ten seconds (one timer, only while the warning shows), and "Verify with
  something else".

Pages the core asks to open (the captcha) open in the browser, or on a phone over the window ([sign-in](../discord/sign-in.md#the-requests)), never from tests or the private test display.

The line under a name (`status_text.rs`: members, friends, DMs and the account's
card) draws the custom emoji a status starts with as its picture; the profile's
bubble, the status popover and the status dialog do too. The last 128 of
those pictures stay in memory when others are let go
(`status_emoji_shown`), and a line whose picture went asks for it again.

Role colours, gradients and display name styles are moved toward the theme's
text colour until they stand out 3.5 to 1 from the ground they're on
(`Look::name` and `Look::styled` in `crates/icebreak-rune-kit/src/ink.rs`), so
a black role reads on a dark theme and a pale one on a light theme.
