# Server and channel settings

## Server settings

A Discord server's settings
(`crates/icebreak-rune-server-admin/src/server_settings/`) open from the
server's menu (Server settings), on the wide frame of `sheet.rs`
(`crates/icebreak-rune-kit/src/sheet.rs`, [settings](settings.md)): the pages
this account may change down its left, each with its icon (`section_icon`),
headed by the server's name and grouped as Discord's are, with Delete Server
after a line for its owner; the open page on the right, its name and Close
over a line and the page in as many columns as its room takes. A page that
never fills a tall window (`short`) makes the window end at its foot or the
sidebar's, whichever is lower; the sidebar stays where it is from page to
page. What each page holds, what this account may do there and what saving
sends are the core's (`ServerSettings`); the screen keeps only its own (an
open dropdown, the description's field, the bar's shake) and lets go of it,
and of the pages' pictures, when they close. Once a page's draft differs from
what Discord has, the unsaved-changes bar floats over its foot with Reset and
Save Changes; leaving the page or the settings then shakes it red instead, as
Discord's does. Escape closes an open dropdown, then a dialog over the page,
then the settings.

- Server Profile (`profile.rs`, its games, traits and card under
  `profile/`): the name; the icon with Change and Remove (the file dialog,
  then the core reads it); the description with what's left of its 300
  characters; the banner's colours as swatches, the chosen one ringed and
  ticked; five places for traits, each a field with its emoji's button,
  which opens the Unicode emoji to search and choose from under them;
  Private Profile, with the card outsiders then see; and Games, a search
  over covers to press, the chosen ones ringed, ticked and listed above to
  take out. The covers are what the members play, or what the search found
  in their place; its list only grows at its end, and stays while a longer
  name is looked for. The card an invite shows follows the draft as it's
  typed. `spread` lays it out from the room there is: on an ultrawide two
  columns of fields, the games and the card; on a full HD window the
  fields, the games and the card; on a laptop one column and the card; on
  a phone the card over the rest. Beside the parts the card stays in view
  as they scroll.
- Engagement (`engagement.rs`): the system messages' channel and its four
  switches, which wait for a channel; the Activity Feed's switch, which says
  so when the server never set it; the default notifications; the inactive
  channel and its timeout, which waits for one; and the Server Widget's switch
  and its invite's channel (`engagement/widget.rs`). Once Discord has the
  widget on, its image shows under a choice of Discord's five styles, loaded
  only while the page is open, over the image's address, the same as Markdown
  and HTML linking to an invite when one is known, the server's ID and the
  widget's JSON address, each to copy. One to four columns hold them, as the
  window has room (`columns`).
- Server Tag (`tag.rs`, its badges' drawings in `badges.rs`): the tag's
  letters, every badge with nothing folded away, every colour with two fields
  for a custom one, and the tag as chat shows it. From 1700 points of room
  they stand side by side, from 700 in two columns; from 2600 the tiles are
  larger. Discord's ten own badges are drawn here in the chosen colours, since
  its CDN has a picture only of a badge a server saved, and then that one
  shows; a pack's badges are cut out of the pack's picture. Without the boosts
  one line says what a tag needs, and nothing can be pressed.
- Boost Perks (`boost.rs`): the server's level and boosts, then a card
  each for the progress bar, with the top of the channel list as it would
  be, the banner and the invite background at 16 by 9, and the custom
  invite link, each with the level it takes as a plain label; four across
  on a wide window, else two over two.
- Roles (`roles/`: the list, the editor, its permissions and its members' tab
  each a file): @everyone's card, the search with Create Role, and the roles
  in their order with how many hold each, Edit (View for a locked one) and
  More (Move Up, Move Down, Duplicate Role, Delete). A role at or above this
  account's highest is locked, with Discord's words why under its lock; the
  others move by dragging their row, a line showing where it would land, or
  from More. A row or Edit opens the editor: the role's name, a notice for a
  locked or managed role, and the Display (name, colour swatches and a custom
  hex, the icon, hoist and mention switches), Permissions (searchable, a
  permission this account lacks or would lose locked with why) and Manage
  Members (search, Add Members, remove) tabs. How they're laid out follows the
  page's width (`Spread`): under 1100 points the open role takes the list's
  place, with Back; from there it's beside the list, a tab at a time; and from
  1900 its three tabs stand in columns beside the list, each scrolling by
  itself. Beside the list a role is always open, at first the first it may
  change, and its members are fetched with it where they have a column
  (`live.rs`). The permissions' groups fill as many columns as their part has
  room for. Delete Role's and Remove member's question, and Add members
  (search, up to 30 ticked), open over the settings; Escape closes them. What
  may change is the core's `RoleRules`.
- Members (`people/`: the page, its columns' widths, a row, the filters, the
  questions and the words each a file): Show Members in Channel List, then the
  search, sent once the typing has stopped for 300 ms (`live.rs`; Enter at
  once), the order and Prune, over the columns' headings, all of which stay at
  the top as the rows scroll under them. The list is one virtualized list of
  54-point rows, only those in view built. Each change of the rows in view
  tells the core (`MemberInput::View`), which asks for the next chunk while
  150 members are still to come and has the pictures of those around them
  ready; twelve empty rows keep the places of the next until they arrive, so
  nothing jumps. The list ends with "You've reached the end.", or with why no
  more came and Try Again. A new search starts at the top, as each page of the
  settings does (`live.rs`). `Columns::of` decides what the page's width has
  room for: how long ago each joined, the join method, the roles as chips with
  "+N" for those that don't fit, and the signals as one icon with a tip; from
  1150 points the user ID; from 1400 the dates and the signals in words, and
  the roles take what's left; and a page with room for two such lists has them
  side by side, two members to a line, under one search. Join Method shows
  only with Manage Server. A heading's button opens its filter's choices in a
  panel under the headings, lit while it narrows the list, with Clear filters.
  A ticked row or the box over them puts Ban, Give Role and Copy User IDs in
  the toolbar's place. A click opens the member's profile over the settings,
  More and a right click their menu. Escape closes that menu, a question, then
  an open filter, before the settings. A phone has no column headings: the
  filters are buttons, and a row is the avatar, the names, the roles and the
  signals.
- Invites: Pause or Enable Invites (Security Actions: how long, invites,
  DMs, Save once changed), Create Invite Link (the invite dialog), and
  the invites with their inviter and channel, code, uses, a countdown drawn
  again each second (`live.rs`), when they were made, and roles, each row with
  Copy and Revoke; muted while paused. Two lists stand side by side once each
  has 1050 points.
- Integrations: Webhooks, Channels Followed and Bots and Apps as cards, side
  by side from 460 points each, with as many cards across as fit. A webhook's
  card opens into its fields and picture, an app's into what it may do
  (`integrations/apps.rs`) and who may use its commands (`commands.rs`), and
  Twitch's or YouTube's into its rules for subscribers (`service.rs`);
  deleting, removing and unfollowing ask first.
- Access (`access.rs`): the three ways to join as options, those this server
  can't take saying why, with what Server Discovery still asks for, and the
  age restriction; the rules, each a field with Move Up, Move Down and Remove;
  and the example rules in full, each with Add.
- App Directory: a row of the sidebar with the external-link icon, which opens
  the browser.
- Safety Setup (`moderation.rs`): four parts, each on its card, in as many
  columns as fit at 420 px or more (one to four): the verification levels
  and the content filters as radio options in Discord's colours, those a
  Community server can't choose in Discord's words why; the switches Show
  Members in Channel List, requiring 2FA for moderators and restricting
  prune to admins; and Activity Alerts with the channel they go to. A
  switch that can't move has a lock and the reason under it. Each choice
  goes to Discord as it's made.
- Audit Log (`audit/`): the rows under their days, each day with how many
  entries it has (`list.rs`). From 860 px of room on, the list and the
  chosen row's details (the newest's until one is chosen) are panes beside
  each other, each scrolling its own, as tall as the page
  (`panes.rs`, which Bans shares). A row is then a line: the action's icon
  with a green plus, an accented pencil or a red minus, the moderator, the
  sentence with its names in bold, the first line of its details where the
  list is 760 px or wider, and the time on the chosen clock. The details
  (`details.rs`) are the action, the day and time, what it was done to,
  the reason, each change with its value before and after, the permissions
  or roles it lists, Only buttons for the filters that would find it, and
  the ids with Copy.
  From 1380 px on a third pane (`side.rs`) has the entries a day as bars
  over the days the list covers, a bar scrolling the list to its day, and
  the people and the actions by how many entries each has, which are the
  filters; Filter by Action's list has Discord's every action too. From
  2400 px on that pane has two columns. Each part says which entries it
  counts: the chart those in the list, the people and actions the newest
  loaded without a filter. With less room the two filters are lists over
  the panes, and under 860 px the page is the list alone, in cards, a card
  with lines opening them, numbered in its kind's colour.
  Only the rows near the view are built (`virtual_rows`). Older entries are
  asked for 15 rows before the end; once Discord refuses them, only Load
  More does. Empty and failed states as Discord words them.
- Bans (`bans.rs`): Discord's words on getting round a ban with a button to
  Safety Setup, the search, which narrows the bans loaded as it's typed, with
  Search for asking Discord, and the bans in columns of 340 px or more, each
  with its reason in up to two lines. From 860 px on, the chosen ban's details
  (the first's until one is chosen) are beside them: the whole reason, Revoke
  Ban, which asks with the ban's dialog (without Ban Members, what it takes),
  the id with Copy and when the account was made. With View Audit Log, Banned
  by and Banned on follow once the ban has been shown for 350 ms and the log
  still has it (`ban_record.rs`); the dialog of a narrow page has them on a
  line that keeps its room. With less room a ban opens that dialog. Only the
  lines near the view are built and their avatars asked for, and the next
  batch is asked for as the last bans come near.
- AutoMod (`automod/`): a card for each kind of rule with Set Up or Create
  while there's room for one, and its rules with what they do, a switch and
  Delete. An open rule's form is beside the cards, or in their place with
  less than two columns of room: what it looks for, its responses, and the
  roles and channels it leaves alone, chosen as chips from a list to tick.
- Community (`community.rs`), Enable Community until the server is one: what
  it brings, what it needs, ticked where the server has it, and the channels
  with Enable Community, which says what it waits for; then the channels,
  the description and language, and Disable Community.
- Server Template (`template.rs`): what a template copies and doesn't, beside
  the title and description to generate one from, or the one there is with
  its link, Sync once it's behind the server, and Delete.
- Emoji, Stickers and Soundboard (`expressions.rs`, `stickers.rs`,
  `soundboard.rs`; what they share in `grid.rs`) fill the page's width with
  as many columns as fit. Over them one panel says what a file must be,
  with Upload, or in a few words why not; files dropped anywhere over the
  settings upload there, and never reach the conversation behind. Under it
  each list's slots used and left, with a bar. An item's uploader is their
  avatar and name, and Delete asks first.
  - Emoji: the static, then the animated, newest first, at least 360 points
    each, side by side once there's room for two columns of both: the picture,
    its name in a field where this account may change it, sent with Enter or
    the tick that shows once it differs, and Delete. Several files dropped at
    once go up one after another, with how many are left, and a line for each
    that didn't.
  - Stickers: tiles of at least 190 points with the picture, name, related
    emoji and description, Edit and Delete. The sticker form: Browse for a
    new one's file, the related emoji, name and description, Upload or
    Update.
  - Soundboard: tiles of at least 340 points with the emoji, name, volume,
    Edit and Delete.
- Delete Server and Transfer Ownership (`ownership.rs`): Discord's
  question with the server's (and the new owner's) name in bold. Delete
  Server asks for the server's name without two-factor authentication;
  Transfer Ownership, from a member's menu on Members, shows both owners'
  avatars, a Verified server's warning and the acknowledgement, then the
  code Discord emailed with Resend. A dialog's field takes the keys when it
  shows, and Escape or a click beside it closes it unless Discord is
  answering.

Access, AutoMod, Community and Server Template lay their parts side by side
(`columns.rs`): as many columns as the page's width takes at 420 points or
more, each 860 at most, and with fewer columns than parts, the parts shared
out evenly in order.

## Channel settings

A Discord channel's or category's settings
(`crates/icebreak-rune-server-admin/src/channel_settings/`) open from Edit
channel (or Edit category) in its menu; a category's heading in the sidebar
opens its menu on a right click. They sit on the same settings frame: the
channel's name (a text channel's with its `#`) over Overview and Permissions,
and Delete Channel (or Category) in red after a line where the channel's menu
offers it, which closes them and asks. What they hold and may change is the
core's (`ChannelSettingsScreen`); the screen keeps only the bar's shake,
whether Add's search has had the keys, and the sidebar's pages and Delete as
they were while Discord was last online (the core names no page while it's
away, and the sidebar stays as it was), takes the keys from the composer as it
opens and gives them back when it closes. The unsaved-changes bar saves the
page's draft, and leaving the page or the settings with changes shakes it.
Escape closes Add, then the question, then an open list, then the settings.

- Overview: the name, and for a text channel the topic, slowmode in a
  list of Discord's intervals, and the Age-Restricted Channel switch.
- Permissions (the page fills the frame and scrolls its own list): the
  notice of whether a channel's permissions follow its category, with
  Sync Now when they don't; Private Channel (or Category), which takes
  View Channel (and a voice channel's Connect) from @everyone, locked
  with why when this account lacks them; and under Advanced Permissions
  the roles and members with an overwrite, 180 px wide with Add, beside
  the chosen one's permissions in Discord's groups, each a `tri_line`
  (denied, left to the roles, or allowed; locked with Discord's words
  where this account lacks it), then Remove for any but @everyone.
- Over the page: Delete Permission Settings, Sync permissions? and
  Discord's refusal to deny a permission to the account's own roles, and
  Add, its search taking the keys, listing the roles without an overwrite
  that match and the members Discord finds, one chosen added at once.
