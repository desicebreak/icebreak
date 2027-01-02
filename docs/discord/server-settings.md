# Server settings

Server settings, in a server's menu after Hide muted channels and in its
header's dropdown after Invite, open Icebreak's version of Discord's Server
Settings (`crates/icebreak-app-admin/src/server_settings/`): a screen over the window, as
Icebreak's own settings are, with the server's name heading a sidebar of the
pages this account may change and the open page beside it. Discord's
client offers its settings to anyone with Manage Server, Manage Roles,
Administrator, Ban Members, Manage Nicknames, either expressions
permission, Manage Webhooks, View Audit Log or View Server Insights
(`canAccessGuildSettings`); Icebreak offers them once at least one page it
has is open to this account. Each page shows only with its own
permission:

- Server Profile, with Manage Server: the server's name (2 to 100
  characters), icon, banner colour, up to five traits, description (up to
  300), up to 20 games, and whether its profile is private.
- [Server Tag](#server-tag), with Manage Server: the tag members may wear
  beside their name, its badge and colours.
- Engagement, with Manage Server: the channel system messages go to and
  which of them Discord sends, the Activity Feed, members' default
  notifications, the inactive channel and its timeout, and the widget.
- Boost Perks, with Manage Server: the server's banner and invite
  background and custom invite link, each locked until its boost level,
  and the boost progress bar.
- [Emoji](#emoji) and [Stickers](#stickers), under Expression, with
  Manage Expressions or Create Expressions: the server's custom emoji and
  stickers.
- [Members](#members), under People, with any of Manage Server, Kick, Ban
  or Time Out Members, Manage Roles and Manage Nicknames: the server's
  members, found by name or id.
- Roles, with Manage Roles, under People: the server's roles, their order,
  and each role's name, colour, icon, permissions and members.
- [Invites](#invites), with Manage Server, under People: the server's
  invites, and pausing invites and DMs.
- [Access](#access), with Manage Server, under People: how people join the
  server, its age restriction, and the rules members agree to.
- [Integrations](#integrations), with Manage Webhooks or Manage Server,
  under Apps: the server's webhooks, the channels it follows, and its bots
  and apps.
- [Safety Setup](#safety-setup), with Manage Server, under Moderation: the
  verification level, the sensitive content filter, whether moderators need
  two-factor authentication, who may prune, and Activity Alerts.
- [Audit Log](#audit-log), with View Audit Log, under Moderation: who did
  what in the server.
- [Bans](#bans), with Ban Members or View Audit Log, under Moderation: the
  server's bans, and revoking one, which takes Ban Members.
- App Directory, with Manage Server, under Apps after Integrations: not a
  page, but a row that opens `https://discord.com/application-directory` in
  the browser; the path is the one Discord's client names.
- [AutoMod](#automod), with Manage Server, under Moderation: the rules by
  which Discord moderates messages.
- [Community](#community), with Manage Server, after a line with no heading:
  enabling Community, and its settings once the server is one.
- Server Template, with Manage Server, after a line with no heading: the
  server's template (`GET /guilds/{id}/templates`), generating one from a
  title of 2 to 100 characters and a description of up to 120 (`POST`),
  syncing it while it is behind the server (`PUT
  /guilds/{id}/templates/{code}`), copying its `https://discord.new/{code}`
  link, and deleting it (`DELETE`) after Discord's question.
- [Delete Server](#delete-server-and-transfer-ownership), last, in red,
  for the owner: deleting the server.

A heading with no page under it doesn't show, so someone who may only
manage roles sees People alone.

Discord's other pages, such as Welcome Screen, are
left out on purpose; the plan is kept outside the repository.

Only the open page's settings are held, from when it opens to when it
closes: opening a page asks Discord for it, and leaving it drops it. Each
page but Members, Invites, Integrations, Safety Setup, Audit Log, Bans and
Server Template, which act at once as Discord's do, edits a draft against
what Discord sent. Once the draft differs, Discord's bar shows over the bottom of the page, "Careful — you have
unsaved changes!", with Reset and Save Changes; until one is chosen,
choosing another page, Escape and the close button shake the bar red
instead, as Discord's does. Save Changes sends only what changed, and
Discord's answer replaces the page, so the bar goes. A refusal keeps the
draft, with Discord's words: a field it refused reads "Name: Must be
between 2 and 100 in length.", from the `errors` of its 50035. A new
snapshot closes the settings once this account may change none of their
pages, or isn't in the server, and a change elsewhere, which GUILD_UPDATE
brings, shows unless the draft changed the same field.

Server Profile reads `GET /guilds/{id}/profile` and saves with `PATCH
/guilds/{id}/profile`, as Discord's page does, with `name`,
`description` and `icon`, a data URI or `null` to remove it; Discord
answers with the profile and sends GUILD_UPDATE. The same request takes the
rest: `brand_color_primary`, a `#rrggbb` of one of the colours Discord's page
offers; `traits`, each `{emoji_id: null, emoji_name, emoji_animated, label,
position}`, of which Discord takes only Unicode emoji; `game_application_ids`;
and `visibility`, 2 for Private Profile and 1 to make it public again. Traits
with nothing written are left out, and one with an emoji alone holds the save
back.

The page opens with the profile, and its games follow: `GET
/guilds/{id}/top-games`, asked for at the same time, gives the 20 the members
play most, and `GET /games` names those and the profile's own, 25 at a time,
with their covers (`cover_image_hash`, or the icon without one, on the CDN's
`/app-icons/`). A search asks `GET
/games/autocomplete?q=…&filter_group=default`, which answers `[{id, name, icon:
{type, value}, platform_availability}]`. That request is read out of Discord's
own web client (January 2027); docs.discord.food doesn't have it. So are its
rules (`crates/icebreak-discord-api/src/service/game_search.rs`): the query is
trimmed, in lowercase, with spaces for `_`, 100 characters at most; the first
goes at once, then one 200 ms after typing stops or 500 ms after the last; 100
answers are kept an hour; a query whose longest answered beginning found
nothing in 7 characters or more isn't asked; and one answered with 429 or a 5xx
other than 503 isn't asked again for a minute. The client's groups are
`showcase`, `default` and `catalog`. Its quick switcher and game mentions ask
for `default`; what its Server Profile page asks for isn't in the part of the
client read.

The list of detectable games that game detection keeps on disk
(`game_detection/catalog/find.rs`) is searched too, off the UI's thread, and
fetched first if it isn't there. What it finds, and what a shorter query's
answer had that still matches, shows at once; Discord's answer adds what's
missing under it, so nothing in the list moves; then `GET /games` brings the
covers. When Discord's search fails, the kept list's games are the result.

Change Server Icon reads
the picture off the UI thread as the [profile
editor](people.md#editing-ones-server-profile) reads an avatar: the middle square,
at most 1024 pixels, with a 128-pixel preview. An animated icon takes boost
level 1 (`ANIMATED_ICON`).

Engagement and Boost Perks read `GET /guilds/{id}` and save with `PATCH
/guilds/{id}`, as Discord's pages do. Engagement sends
`system_channel_id`, `system_channel_flags`,
`default_message_notifications`, `afk_channel_id` and `afk_timeout`. Its
four switches each turn a bit of `system_channel_flags` off, as Discord's
page has them: welcome messages (1), the sticker reply to them (8), boosts
(2) and setup tips (4); bits Icebreak doesn't show stay as Discord has
them. The switches wait for a system channel and the timeout for an
inactive channel, offering Discord's 1, 5, 15 and 30 minutes and 1 hour. The
Activity Feed is one of two `features`, `ACTIVITY_FEED_ENABLED_BY_USER` and
`ACTIVITY_FEED_DISABLED_BY_USER`, never both; the save sends the server's
features with the one in place of the other. A server with neither leaves it
to Discord, which doesn't document what it then does, so the page says it was
never set. The widget's `widget_enabled` and `widget_channel_id` come with the
guild, and it saves on its own, with `PATCH /guilds/{id}/widget` and
`{enabled, channel_id}`, after the rest. While it's on the page shows its
image, `GET /guilds/{id}/widget.png` without a token, with `style` one of
`shield` and `banner1` to `banner4`; the style is only in the address, and
Discord keeps none. The Markdown and HTML link it to the server's vanity
invite, or to the most used of `GET /guilds/{id}/invites` that never expires,
has no limit and gives no role. `widget.json` would name one too, but
fetching it can make an invite, so Icebreak doesn't.
The channel lists are the server's text channels, without forums and
announcement channels, and its voice channels, each in the sidebar's
order. Boost Perks sends `banner`, `splash` and
`premium_progress_bar_enabled`: the banner opens at level 2 (`BANNER`), an
animated one at level 3 (`ANIMATED_BANNER`), and the invite background at
level 1 (`INVITE_SPLASH`), and each names its level. Both pictures are read as the icon is, cut to
16:9, at most 1920 by 1080, with a 480 by 270 preview. GUILD_UPDATE, which
follows each save, reaches the open page, so a level reached elsewhere
unlocks its pictures; it keeps the snapshot's banner and owner current too.

Boost Perks' custom invite link is the guild's `vanity_url_code`. It takes
level 3 (`VANITY_URL`) and Create Invite, and goes with `PATCH
/guilds/{id}/vanity-url`, `{code}`, 2 to 25 letters, numbers or hyphens, or
`null` to clear it, which is all a server that lost its level may do. It's
sent before the page's other changes, so a link someone else has leaves the
draft whole.

The fake's "Server" is the one to test these pages on; its comments say
what each route takes and refuses. `scripts/ui-session do 'pick ...'`
chooses a server icon, banner, invite background, role icon, emoji or
sticker as the file chooser would; `scripts/ui-session --help` lists them.

## Server Tag

Server Tag reads the tag from `GET /guilds/{id}/profile` (`tag`, `badge`,
`badge_color_primary`, `badge_color_secondary`, `badge_hash`, `visibility`)
and whether the server may have one from `GET /guilds/{id}`: the feature
`GUILD_TAGS`, which takes 3 boosts its level doesn't use. That and the
packs' prices (Pets 3, Flex 5, Plant 3, Creepy crawlies 2) are the
`boost_price` of the listings `GET /store/published-listings/skus` gives for
Discord's Guild Powerups application. Save Changes sends
`PATCH /guilds/{id}/profile` with the badge and its colours, and `tag` only
when it changed, 2 to 4 letters or numbers, or `null` for none: a new tag
comes off everyone who wears it, as Discord's page warns.

The badges are Discord's types 0 to 9 for every tag, and 21 to 40 in four
packs, each with a feature of its own (`GUILD_TAGS_BADGE_PACK_PETS` and so
on). `/clan-badges/{guild}/{badge_hash}.png` is the picture of the badge as
saved; the packs' pictures are the ones their features document. The colours
offered and the badges' order come from Discord's web client, as the docs list
neither; any other colour may be written. A private profile (`visibility` 2) is pointed out,
as the tag's card then shows nothing to others.

## Roles

Roles lists the server's roles highest first, @everyone apart above them
as Default Permissions, with each one's members, a search box and Create
Role. Discord's client lets this account change only roles below its
highest, unless it owns the server; the rest show a lock, whose tooltip
gives Discord's reason, "Role is locked because it is your highest ranked
role…" or "…a higher rank than your highest role.", and open to be viewed.
A role an integration manages, a bot's or the boosters', can't be copied,
deleted or given by hand. Dragging a row, or its menu's
Move Up and Move Down, reorders the roles below the locked ones.

A role opens on three tabs, as Discord's editor has them:

- Display: the name, up to 100 characters; a colour from Discord's 20
  swatches, any other written as `#rrggbb` in place of Discord's colour
  picker, or none (Discord's grey, saved as 0), keeping a gradient's
  other colours as they are; the icon, from boost level 2 (`ROLE_ICONS`),
  an image up to 256 KB and not animated, read at most 128 pixels square,
  or a Unicode emoji typed or pasted in place of Discord's emoji picker,
  each taking the other's place; "Display role members separately" and
  "Allow anyone to @mention this role".
- Permissions: Discord's 49 permissions in its eight groups, with its
  titles and descriptions (51 on a Community server, with Stage's), a
  search box, and Clear permissions. They're switches, as Discord's are,
  in a list view that makes only the rows in sight. A
  switch is locked when this account holds that permission through none
  of its roles, or when turning it off on one of its own roles would take
  it from the account; the lock's tooltip gives Discord's reason. Clear
  permissions is locked the same way.
- Manage Members: the role's members, with a search box, Remove for each,
  after "Remove member", and Add Members, which searches the server's
  members and adds up to 30 at once.

The draft is the order and the open role. Save Changes sends the order
first, then the role whole, as Discord's client does; opening another role
or leaving Roles with changes shakes the bar. Create Role, Duplicate Role,
Delete (after "Delete Role"), Add Members and Remove go at once. A copy is
named "{name} copy", as Discord names it, takes the role as its draft
stands, and goes just below it. Created and copied roles open.
GUILD_ROLE_CREATE, GUILD_ROLE_UPDATE and GUILD_ROLE_DELETE reach the open
page: a role changed elsewhere shows unless the draft changed the same
field, and one deleted elsewhere closes if it was open.

Roles reads `GET /guilds/{id}` for the roles, boost level and features,
and `GET /guilds/{id}/roles/member-counts` when it opens, and holds them
only while it's open. Creating, copying, deleting or editing a role reads
the roles again but not the counts, as Discord's client keeps its own: a
role keeps the count it had, and a new one shows 0. Giving or taking a
role shows its members again first, then its count once Discord sends
it. Members come by id, with names from those Icebreak already knows or
asks the gateway for. It saves with:

- `PATCH /guilds/{id}/roles`, `[{id, position}]`, only the roles that
  move; @everyone stays at 0.
- `PATCH /guilds/{id}/roles/{role}`: `name`, `permissions` as a decimal
  string, `color`, `colors` (`primary_color`, `secondary_color`,
  `tertiary_color`), `hoist`, `mentionable`, `unicode_emoji`, and `icon`,
  a data URI or `null`, only when it changed.
- `POST /guilds/{id}/roles`, `{name: "new role", color: 0, colors,
  permissions: "0"}`; a copy then saves its fields with the PATCH above,
  and moves.
- `DELETE /guilds/{id}/roles/{role}`.
- `GET /guilds/{id}/roles/{role}/member-ids`, up to 100, then the members
  by id over the gateway.
- `PATCH /guilds/{id}/roles/{role}/members`, `{member_ids}`, to add.
- `PATCH /guilds/{id}/members/{user}`, `{roles}`, with the role left out,
  to remove, as Discord's client does; Icebreak first asks the gateway for
  the member's roles, and refuses, "Icebreak doesn't know that member's
  roles yet. Try again.", if it still doesn't know them.

## Emoji

Emoji lists the server's custom emoji from `GET /guilds/{id}/emojis`, in
two lists, Emoji and Animated Emoji, newest first, each headed with the
slots used and left: the picture, the name and who uploaded it. Each kind has 50 slots, or 200
with `MORE_EMOJI`, or 50 more than `premium_features.
additional_emoji_slots` gives, whichever is most; without
`premium_features`, boost levels 1 to 3 give 100, 150 and 250. Manage
Expressions changes any emoji, Create Expressions only those its account
uploaded, as Discord's does. A name changes in place, sent with `PATCH
{name}` on Enter or with Save name, and Delete asks, which Discord's client
doesn't, then sends `DELETE`; both show before Discord
answers, and the list Discord then gives is taken once no other answer is
still to come. A name keeps only letters, digits and `_`, at most 32, and
at least 2, padded with `_`, as Discord's client makes it.

Upload Emoji chooses a file, as Discord's does without its Emoji Studio,
which Icebreak leaves out with its crop, zoom, rotation and flip: a still
picture is cut to its middle square and made at most 128 pixels, a GIF
goes as it is, and over 256 KB is refused with "That emoji was too big!
Emoji must be under 256 KB." A dialog shows it and asks its name, the file's name made valid, where spaces
turn to `_` as they're typed; Upload sends `POST {name, image}`. Several files dropped on the page go up without
the dialog, each read and sent once Discord has answered for the one before,
and one that fails is named with why. With no
slot of its kind left it says "This server does not have any open emoji
slots!", as it does for Discord's 30008 and 30018. GUILD_EMOJIS_UPDATE
changes the snapshot's emoji, and the open page then asks Discord again,
as Discord's does, unless its own request will bring the list anyway.

## Stickers

Stickers lists the server's stickers from `GET /guilds/{id}/stickers` in
Discord's order, with the slots used and left: 5, then 15, 30 and 60 at
levels 1 to 3, or 120 with `MORE_STICKERS`, or 5 more than `premium_features.
additional_sticker_slots` if that's more. Discord's cards for each level
and its offers of boosts are left out. Upload Sticker shows with Create
Expressions while a slot is left. A tile has the sticker's picture, name,
related emoji, description and uploader, with Edit and Delete for those this
account may change, by the same rule as Emoji's. Delete asks, then sends
`DELETE`; a Lottie sticker has no picture.

Upload Sticker and the pencil open Discord's form: the file, chosen with
Browse, PNG, APNG, JPEG or GIF, which an edit can't change; Related Emoji,
an emoji typed or pasted, without Discord's emoji picker; the Sticker
Name, 2 to 30 characters; and the Description, empty or 2 to 100. A GIF,
an APNG, or a PNG of 512 KB or less goes as it is; another picture is made
a PNG within 320 pixels; over 512 KB is "That sticker was too big!
Stickers must be under 512 KB", and an unreadable file "Invalid sticker
file". Upload sends `POST` as multipart form data with `name`, `tags`,
`description` and `file`, and Update `PATCH {name, tags, description}`;
Discord's refusal shows in the form, in its words. GUILD_STICKERS_UPDATE
keeps the open page current, keeping who uploaded each sticker, which it
doesn't say.

## Soundboard

Soundboard lists the server's soundboard sounds from `GET
/guilds/{id}/soundboard-sounds` with the slots left for the server's boost
level (8, 24, 36 and 48 for levels 0 to 3, 200 with `MORE_SOUNDBOARD` as
Discord's client counts them, or 8 more
than `additional_sound_slots`, whichever is most), each sound's emoji, name and
uploader. Manage Expressions edits or deletes any sound; Create
Expressions uploads new sounds and edits or deletes its account's own.

Upload Sound and the pencil open a dialog with the sound's name (2 to 32
characters), volume slider (0% to 100%), optional Unicode emoji and, for new
sounds, a file picker for MP3 or OGG files up to 512 KB. Upload encodes the
audio as a data URI and sends `POST /guilds/{id}/soundboard-sounds`, Save sends
`PATCH /guilds/{id}/soundboard-sounds/{sound}`, and the X asks first, as
Discord's client does, then sends `DELETE /guilds/{id}/soundboard-sounds/{sound}`,
stepping up for two-factor authentication if Discord asks.

Unlike Discord's client, it neither plays a sound from its row nor trims or
re-encodes a file: a clip longer than Discord allows goes up as it is, and
Discord's refusal shows in the dialog.

## Members

Members is Discord's Server Members page, for a Community server too, which
Discord's client sends to a page in its channel list. Its heading reads
"Recent Members", or "Search Results" once a search, an order or a filter is
chosen, with how many match. Each row has the member's avatar and name, in
their highest coloured role's colour, with the username under it when it
differs; Member Since and Joined Discord, as Discord words them, "3 days ago"
(Discord's months are 30 days and its years 360), and the dates; Join Method,
with Manage Server: the invite's code, "Server Discovery", "Bot Invite",
"Manual Verification (code)" and so on, or "Unknown"; their roles; their user
ID where there's room; and Discord's signals, each with its tooltip: timed
out, with the time left, unusual DMs in the last two days, suspected spam, and
a name AutoMod quarantined. A row opens the member's profile, and a right
click or More their menu, which acts in the settings' server; once a nickname,
timeout, kick or ban from it is done, the search runs again.

`POST /guilds/{id}/members-search` finds them as Discord's client does:
`{"or_query": {}, "and_query": {}, "limit": 250}` for the newest, and the
search box, 300 ms after typing stops, splits its text at commas into ids,
17 to 19 digits, for `and_query.user_id` and names for
`and_query.usernames`; one character searches nothing. Sort chooses
Discord's four orders, by when members joined the server or Discord,
newest or oldest first. Each column's filter goes in `and_query` as well:

- Member Since: `guild_joined_at`, a `range` from so many days ago in Unix
  milliseconds;
- Joined Discord: `user_id`, a `range` from the first id an account made then
  has, beside the ids searched for;
- Join Method: `join_source_type`, any of those chosen; `source_invite_code`,
  any of the invites typed, ten at most; `did_rejoin` and `is_pending`, `true`
  for those who left and came back and those who haven't passed the member
  verification;
- Roles: `role_ids`, any of at most ten, as Discord takes them;
- Signals: `safety_signals` in `or_query`, as any of those chosen matches.

The list is one list, without pages. Discord sends 250 at a time; once fewer
than 150 of those fetched are left past the last row in view, the next chunk
is asked for, `after` the last member's join time and id. The rows to come
have their places before they do, so nothing moves as they arrive. A chunk
Discord doesn't send shows why with Try Again in its place, and asks for
nothing more until then. After a change the search asks for as many as are
listed, 1000 at most, which is the most Discord sends at once; those past
them stay, and so does the place scrolled to. While Discord indexes the
server it answers 202; Icebreak says "Before searching, we need to index this
server. Give us a bit.", waits the `retry_after` it gives and asks again,
three times at most. With no match the page says "No members match these
search results."

The page holds the members fetched, and only those in view have rows, and
with a few either side of them, avatars.

Ticked members can have this done to them together; the box over the list
ticks everyone fetched:

- Ban, with Ban Members and Manage Server, asks with their names, how much of
  what they wrote goes and a reason, then sends `POST
  /guilds/{id}/bulk-ban/v2`, 200 at a time. Those who rank as high as this
  account or higher are left out, and the question says so. The banned leave
  the list at once, since Discord's search may find them a while longer.
- Give Role, with Manage Roles, offers the roles this account may give, and
  sends `PATCH /guilds/{id}/roles/{role}/members`, 30 at a time.
- Copy User IDs.

Prune, with Manage Server and Kick Members, or Administrator where the server
has `PRUNE_REQUIRES_ADMIN`, asks who wasn't seen for 1, 7 or 30 days and which
roles to include, and counts them with `GET /guilds/{id}/prune`; Prune waits
for a count above none, and sends `POST /guilds/{id}/prune` without waiting
for Discord to kick them all.

Show Members in Channel List, with Manage Server, is the server's
`ENABLED_MODERATION_EXPERIENCE_FOR_NON_COMMUNITY` feature, sent with `PATCH
/guilds/{id}` among the features the server has just then. A Community server
always lists it, so it has no switch. It changes Discord's own apps:
Icebreak's channel list doesn't show Members.

Left out: the mod view, Select by List (the search takes several names or ids
at once, which the box over the list then ticks), and the count of members
who joined since the page opened.

## Invites

Invites lists the server's invites from `GET /guilds/{id}/invites`, by
their inviter's username, as Discord's page does: the inviter's avatar
and username with the channel under it, the code, the uses, "3" or "3/10",
when it expires, counting down each second as "DD:HH:MM:SS", or "∞" for
never, when it was made where there's room, and the roles it gives; an invite
whose members leave again once they go offline says Temporary. A row's Copy
copies its `https://discord.gg/{code}` link, and its X revokes
the invite at once with `DELETE /invites/{code}`, without asking, as
Discord's does. Create Invite Link opens Icebreak's invite dialog for the
server, and the list asks Discord again once it makes the invite.

Pause Invites, or Enable Invites while they're paused, opens Security
Actions: a duration of 1 to 24 hours, 2 at first, and the Pause Invites
and Pause DMs switches as the server has them; Save waits for a change,
then sends `PUT /guilds/{id}/incident-actions` with
`invites_disabled_until` and `dms_disabled_until`, the same time that many
hours on, or `null`, and `lockdown_duration_hours`. Invites are paused
while the server's `incidents_data` says so, or it has `INVITES_DISABLED`;
their rows dim. GUILD_UPDATE keeps it current. The server's guild object
from READY, GUILD_CREATE or GUILD_UPDATE carries both
(`Server::invites_paused`), and for an account that may Manage Server
its rail tooltip says "Invites paused for this server" under its name,
as Discord's (module 347951); see
[navigation](../client/navigation.md). The questions Discord's
client asks after resuming go only to its analytics, and are left out.

## Access

Access reads `GET /guilds/{id}`, `GET /guilds/{id}/profile` and `GET
/guilds/{id}/member-verification` as it opens, and for a Community server
that isn't in Server Discovery, `GET /guilds/{id}/discovery-requirements`.
It edits a draft, which the bar saves; after a save it reads them again, so it
shows what Discord made of it. A change made elsewhere shows when it's next
opened.

- **How people join.** Invite Only, Apply to Join and Discoverable are the
  profile's `visibility` 2, 3 and 1 (`PATCH /guilds/{id}/profile`), and
  Discoverable also the `DISCOVERABLE` feature (`PATCH /guilds/{id}`).
  Discoverable takes a Community server, Administrator, and what Server
  Discovery asks for, listed under the choices while something is missing.
  A server with `MEMBER_VERIFICATION_MANUAL_APPROVAL` shows as Apply to Join;
  Discord doesn't let a client set that feature.
- **Age-Restricted Server.** `PATCH /guilds/{id}` with
  `owner_configured_content_level`, 3 or 0.
- **Server Rules.** `PATCH /guilds/{id}/member-verification` with `enabled`
  and `form_fields`. The rules are the `TERMS` field's `values`, up to 16 of
  300 characters; the form's other fields are read again and sent as they are.
  Whether the rules are on comes from `MEMBER_VERIFICATION_GATE_ENABLED`.
  Discord's four example rules can be added.
## Integrations

With Manage Webhooks, the page lists the server's webhooks from `GET
/guilds/{id}/webhooks`, and with Manage Server its bots, apps and services
from `GET /guilds/{id}/integrations`; each is asked for only with its
permission, as Discord's client does. Something's date is its id's.

- **Webhooks**: who made each and when, and its channel. New Webhook makes one
  in a text channel (`POST /channels/{id}/webhooks`, named "Spidey Bot" or
  "Captain Hook" when no name is typed, as Discord's client names it). The
  pencil opens its name, picture and channel, saved with `PATCH
  /webhooks/{id}`, `{name, channel_id, avatar}`, the picture as image data, or
  null to have none, only when it changed. Copy Webhook URL copies
  `https://discord.com/api/webhooks/{id}/{token}`, for one Discord gives the
  token of. Delete sends `DELETE /webhooks/{id}` after Discord's question.
- **Channels Followed**: the webhooks of type 2, by the server and channel
  they follow, which Discord leaves out once whoever followed it can't see it,
  and the channel they post to, which the pencil changes. Unfollow deletes the
  webhook, after asking.
- **Bots and Apps**: who added each and when, whether Discord verified its bot
  and whether it has commands, by its scopes. Manage opens what the app says
  of itself, its bot's id and scopes, or a Twitch or YouTube account's
  subscribers and their role, and Remove Integration, which asks, then sends
  `DELETE /guilds/{id}/integrations/{id}`: Discord kicks its bot and deletes
  its webhooks.

Manage also holds, each change sent as it's made:

- for Twitch and YouTube, what becomes of someone whose subscription ends
  (`expire_behavior`), the days of grace before it (`expire_grace_period`: 1,
  3, 7, 14 or 30) and Twitch's emoji (`enable_emoticons`), with `PATCH
  /guilds/{id}/integrations/{id}`; and Sync Now, `POST
  /guilds/{id}/integrations/{id}/sync`. Both answer 204, so the list is asked
  for again.
- for an app with commands, and with Manage Roles, who may use them. The
  commands are the app's in `GET /guilds/{id}/application-command-index`, and
  their rules `GET /applications/{id}/guilds/{id}/commands/permissions`. A rule
  lets a role, a member or a channel use it or not; the server's id is
  @everyone and that less one every channel. `PUT
  /applications/{id}/guilds/{id}/commands/{id}/permissions` replaces one
  command's, or with the app's id in the command's place those of every command
  without its own. A member's rule shows and can be changed or removed, but
  only roles and channels can be added.

This account's own Twitch and YouTube accounts (`GET /users/@me/connections`)
that the server hasn't connected have a card with Connect: `POST
/guilds/{id}/integrations`, `{type, id}`.

Left out: a picture for a webhook before it's made, and Discord's Mod View of
a member.

## Safety Setup

Safety Setup is Discord's page of that name for a server that isn't a
Community one, without what Icebreak leaves out: the mod queue and Member
Verification. Each choice goes to Discord as it's made, without the bar, and
shows while Discord takes it; a refusal puts back what Discord has, with its
words.

- **Verification Level**: None, Low, Medium, High and Highest, each with
  Discord's colour and what it asks of members, from a verified email to a
  verified phone. A Community server can't have None, which says "This
  option is not available for Community Servers." Saved with `PATCH
  /guilds/{id}`, `{verification_level}`.
- **Require 2FA for moderator actions**: only the owner, with two-factor
  authentication on, may move it, as Discord's client decides. For anyone
  else the line under it says why: "This setting can only be changed by a
  server owner with 2FA enabled on their account.", or for an owner
  without 2FA, "To change this setting, first enable 2FA on your
  account."; a Discoverable server keeps it
  on. Saved with `POST /guilds/{id}/mfa`, `{level}`, 1 or 0, which Discord
  holds back until the owner [confirms](#two-factor-authentication).
  Whether this account has 2FA on comes from READY's `mfa_enabled`, kept
  current by USER_UPDATE.
- **Sensitive content filters**: everyone's images, those of members
  without roles, or no one's; a Community server filters everyone's. Saved
  with `PATCH /guilds/{id}`, `{explicit_content_filter}`.
- **Show Members in Channel List**, **Restrict member prune to admins** and
  **Activity Alerts** are features of the server's:
  `ENABLED_MODERATION_EXPERIENCE_FOR_NON_COMMUNITY`, `PRUNE_REQUIRES_ADMIN`
  and `NON_COMMUNITY_RAID_ALERTS`. Each is saved with `PATCH /guilds/{id}`,
  `{features}`, every feature the server has with that one added or taken
  out. A Community server always shows the members page, and has Activity
  Alerts unless `RAID_ALERTS_DISABLED` is among its features. Only the owner
  may restrict pruning, which Discord enforces. The members page is in
  Discord's own channel list; Icebreak's has none.
- **Safety Notifications Channel**: the text channel Activity Alerts go to,
  saved with `PATCH /guilds/{id}`, `{safety_alerts_channel_id}`. Without
  one the alerts can't be turned on.

On a Community server Discord's client spreads these over its own Safety
Setup pages; Icebreak keeps them on one, with Discord's Community wording.

## Audit Log

Audit Log is Discord's page of that name: who did what in the server,
newest first, each row with the moderator's avatar, Discord's sentence for
it, such as "**alice** kicked **mallory**", and when, as Discord's client
words it: "Today at 16:20", "Yesterday at …", "Last Monday at …", then the
day. `GET /guilds/{id}/audit-logs?limit=50` fetches the newest 50, and
older ones follow with `before`, the last entry's id, as the list nears its
end or Load More is pressed, while the last page was full.
Filter by User and Filter by Action ask again from the newest, with
`user_id` and `action_type`; the actions are Discord's 68, in its order.
Until Discord answers, the entries already loaded that match show, so a
filter never waits; choosing another while one is being answered drops that
answer, where Discord's client ignores the choice. With no filter again the
entries loaded without one are back and nothing is asked. With no entries
the page says "No Logs Yet"; a refused first page says "This is Awkward",
or keeps the matching entries with Load More to ask again, and a refused
older one stops loading until Load More.

Each page Discord sends is put into words once, as it arrives
(`crates/icebreak-app-admin/src/server_settings/audit_log.rs`), and only the words are kept.
They are Discord's, from its web client's templates:

- **Rows.** Entries by the same moderator, of the same action, to the same
  thing and with the same options, within 30 minutes of the first, show as
  one row, of at most 51, with when the first and last were, "Today at
  16:20—Today at 16:41"; invites, messages, members moved or disconnected,
  channel and role moves, bots added, prunes and command permissions never
  group. An entry whose target is gone and has no name is dropped, but for
  the actions that have none.
- **Sentences** for every action Discord's client words, from "made changes
  to" a server to AutoMod's and Server Guide's, with each channel's kind
  for a new channel or thread, and Discord's four forms for members moved
  or disconnected from voice. An action Discord's client has no sentence
  for reads "{user} made changes".
- **Names.** A channel is `#name` where it holds messages; a role, emoji or
  channel by the server's names, a user, webhook, integration, thread,
  event, AutoMod rule or app command by the names Discord sends with the
  page, and something deleted by the name its deletion recorded, also on
  earlier rows; failing those, the name its own changes give, then its id.
- **Lines.** A row's lines, in its details or under it, are numbered
  "01—" and on in the green, yellow or red of making, changing or
  removing. The reason comes first, "With reason **spam**", then each
  change in Discord's words for the kind of thing changed: the server, a
  channel and its permission overrides, a member, a role, an invite, a
  webhook, an emoji, a sticker, an integration, a stage, an event and its
  recurrences, a thread, an AutoMod rule, a sound, a voice channel's status,
  onboarding and its questions, the Server Guide, member applications and
  the server profile. A role's permissions granted or denied, and a channel
  override's granted, denied or reset, list each permission by Discord's
  name under their line ("Manage Channel" and "View Channel" for a
  channel's); a member's roles added or removed list each role; a timeout
  gives its end as the times above. A deletion shows only its reason, but
  for a kick, prune or ban, and keys Discord's client hides, such as a
  channel's overwrites or a sticker's asset, stay hidden.

Icebreak differs where Discord's client needs what it doesn't hold: Filter
by User lists the moderators the fetched entries name, where Discord's
lists the loaded members with moderation permissions; a
narrow page's row has no action icon beside the avatar; a channel's type reads as its kind, where
Discord's client shows its number; and an app's, an emoji's or a forum
tag's picture is left out of its line, as are the answers under a changed
onboarding question and the Server Guide's changed items. Load More shows
while there may be more, where Discord's waits for three pages loaded by
scrolling.

A row holds its sentence as one string, with its bold and times marked
in it, its oldest entry's id as a number, and its moderator as a place in
the user filter's list, whose avatar its rows share; only the open row's
lines are made for the screen. A filter shares the rows it shows with those
kept for when it's off. The days, the entries a day and the counts by
person and action (`AuditSummary`) are worked out once as entries arrive.
A change's values before and after are kept beside its line where Discord
sent both and they read as something (`render/sides.rs`): not for a
picture's hash, a list or a time.

## Bans

Bans is Discord's Server Ban List: the server's bans in Discord's order, in
one list, each with its avatar, name, username and reason.
`GET /guilds/{id}/bans?limit=1000` fetches them, and while the last batch was
full, coming within 200 of the last one fetched asks for the next batch after
its last user's id. What's typed in the search narrows those fetched at once;
Search, or Enter in its box, asks `GET /guilds/{id}/bans/search` with the first name typed
as `query` and every user id, 17 to 19 digits, as `user_ids`, split at
commas, and adds what Discord finds; emptying the box shows them all again.

A ban opens a dialog with the username, its reason or "No reason
provided", and, with Ban Members, Revoke Ban and Done. Revoke Ban sends
`DELETE /guilds/{id}/bans/{user}`, which Discord may hold back for
[two-factor authentication](#two-factor-authentication); the ban goes from
the list once Discord lifts it, and a refusal shows in the dialog. While
Bans is open, GUILD_BAN_ADD adds a ban made elsewhere, without a reason as
in Discord's client, and GUILD_BAN_REMOVE takes one off. The page holds the
bans fetched, and only those on the screen ask for avatars. Discord gives no
time or moderator with a ban, but its audit log has both: with View Audit
Log, the ban whose details show is looked up with `GET
/guilds/{id}/audit-logs?limit=1&action_type=22&target_id={user}`, once it has
been shown for a moment, never for the whole list. The answer is kept by
user while the page is open, so nobody is asked about twice unless they're
unbanned and banned again. Discord keeps the log for 45 days; for an older
ban, or a refusal, the two stay out without an error.

## AutoMod

AutoMod lists the server's rules from `GET
/guilds/{id}/auto-moderation/rules` under the kinds Discord has: mention spam,
suspected spam and commonly flagged words, one rule each, and custom words,
six. A rule's switch sends `PATCH .../rules/{rule}` with `enabled` at once, and
its bin asks first, then sends `DELETE`. Discord doesn't tell a user account of
rules changed elsewhere; they show when the page is next opened.

A rule opens in a form, whose draft the bar saves: `POST` for a new one, and
`PATCH` with every field of the form for one Discord has. Opening another rule
with changes shakes the bar.

- **What it looks for**: for custom words, `keyword_filter` (up to 1000, of 60
  characters, split at commas and lines), `regex_patterns` (10, of 260, one a
  line) and `allow_list` (100); for flagged words `presets` and `allow_list`
  (1000); for mentions `mention_total_limit`, 1 to 50, and
  `mention_raid_protection_enabled`.
- **What it does**: block the message, with a custom message; send an alert to
  a text channel; and, for custom words and mentions, time the member out,
  which takes Time out members. A rule needs one of them.
- **Whom it leaves alone**: up to 20 roles and 50 channels.

Rules of other kinds, such as those for members' profiles, can be turned on,
off and deleted, not edited. The sensitive content filter is on Safety Setup,
which the page opens.

## Community

For a server that isn't a Community, the page says what it brings and needs,
and enables it with `PATCH /guilds/{id}`: `COMMUNITY` added to `features`, the
rules and updates channels, at least a low verification level, everyone's
images filtered, and, if chosen, mention notifications by default. Either
channel may be `"1"`, which has Discord make `#rules` or `#moderator-only`:
docs.discord.food says so of the rules channel, and Discord's client does the
same for the updates channel. Enabling waits for the box that agrees. Enabling
and disabling take Administrator.

For a Community server it holds the rules, updates and safety channels, the
description and the primary language (`preferred_locale`), saved by the bar.
Disable Community asks first, then takes `COMMUNITY` and `DISCOVERABLE` out of
`features`. Discord's wizard can also take risky permissions from ;
Roles does that here.

## Delete Server and Transfer Ownership

Both are the owner's, as in Discord's client: an owner who may give the
server up, with two-factor authentication on if the server's moderators
need it (`isOwnerWithRequiredMfaLevel`). Whether the server needs it comes
from its `mfa_level`, kept current by GUILD_UPDATE.

Delete Server, the sidebar's last row, opens "Delete 'Server'": "Are you
sure you want to delete **Server**? This action cannot be undone." Without
two-factor authentication on, it asks for the server's name too, compared
in any case and untrimmed, as Discord's is, and a wrong one says "You
didn't enter the server name correctly". Delete Server sends `POST
/guilds/{id}/delete` with no body, which Discord holds back for
[two-factor authentication](#two-factor-authentication) when it's on;
GUILD_DELETE then takes the server away.

Transfer Ownership is in a member's menu on [Members](#members), in its
own red group before Copy User ID, as Discord's client has it there and
only there; it isn't offered for this account or a bot. Its dialog says
"This will transfer ownership of **Server** to **bob**. This cannot be
undone!" with both owners' avatars, and Transfer Ownership waits for the
box "I acknowledge that by transferring ownership of this server to
**bob**, it officially belongs to them." A Verified or Partnered server's
box stays off, under Discord's notice that the Community team handles
those. With two-factor authentication on, or without an email address,
it sends `PATCH /guilds/{id}` with `{"owner_id", "code": null}`, which
two-factor authentication confirms; otherwise `PUT /guilds/{id}/pincode`
has Discord email a code, the dialog asks for it, with "Didn't receive a
code or it expired? Resend it.", and the `PATCH` sends it as `code`.
Discord's 50164 reads "Server ownership transfer failed. It looks like the
new owner is ineligible for Server Monetization." Whether the account has
an email address comes from READY's `user.email`, kept current by
USER_UPDATE.

Icebreak differs from Discord's client in waiting: Discord's closes each
dialog as it sends, and drops any refusal but 50164 unseen, where
Icebreak's dialogs wait for Discord's answer and show a refusal in them.
Once Discord deletes or gives the server away, the settings close. Left
out: the server's icon beside its name, a nickname's "AKA" in the
transfer's text, and the Server Monetization notice.

To test either against the fake, `POST /_control/guild` makes "Server"
Alice's; its comment says how.

## Channel settings

A voice channel's Overview has a Region Override for members who can manage
the channel; a stage channel's has none, as in Discord's client. It lists
the server's regions that are neither deprecated nor hidden. Automatic lets Discord
choose a region for the channel. Saving applies the selection to the channel
for everyone.

Edit channel, in a channel's or category's menu, opens its settings over
the window, as Discord's client does (`crates/icebreak-app-admin/src/channel_settings/`,
`crates/icebreak-rune-server-admin/src/channel_settings/`), with the server settings'
frame and
unsaved changes bar. The menu offers it with Manage Channels or Manage
Permissions (Discord's Manage Roles) there, and each page shows only with
its own: Overview with Manage Channels, Permissions with Manage
Permissions. Delete Channel (or Delete Category), the sidebar's last row,
for whoever the menu offers it to, closes the settings and asks as the
menu's Delete channel does. Leaving a page or the settings with unsaved
changes shakes the bar, and the settings close once this account may
change neither, or the channel is gone.

Overview is the name, and for a text channel its topic, slowmode, one of
Discord's from 0 to 6 hours, and age restriction; a voice channel or a
category has only its name. A text channel's are read with `GET
/channels/{id}` as Overview opens, and saved with `PATCH /channels/{id}`.
Names are 1 to 100 characters, a text channel's lower case with dashes
for spaces, and topics up to 1024, checked before asking.

Permissions is Discord's Channel Permissions page:

- **Sync notice.** A channel in a category whose permissions this account
  may also change says whether its overwrites match the category's,
  "Permissions synced with category: Talk", and if not offers Sync Now,
  which asks "Sync permissions?" first. An overwrite that allows and
  denies nothing doesn't count.
- **Private Channel.** The switch denies @everyone View Channel, and for a
  voice channel Connect as well, or no longer either way. Without every
  permission, turning it on gives this account an overwrite of its own
  that keeps them, as Discord's client does.
- **Advanced permissions.** On the left are the overwrites: @everyone
  first, then roles highest first, then members by name, with "+" to add
  a role or member. On the right are the shown overwrite's permissions,
  with Remove for any but @everyone. Each permission is Discord's three
  buttons: deny, neither (left to the roles), and allow. They come in
  Discord's groups for the channel's kind (`generateChannelPermissionSpec`),
  with its words for a channel or a category, as the list view's rows.
- **Locks.** As Discord's client decides, this account may change only a
  permission it holds across the server, and never Manage Permissions,
  unless it has every permission or the channel's own overwrites give it
  Manage Permissions. A locked permission shows a lock whose tooltip says
  "You cannot modify this permission because none of your roles have
  it."
- **Denying yourself.** A change after which this account couldn't do
  that in the channel is refused with Discord's "Pretty sure you don't
  want to do this".

Saving sends each changed overwrite with `PUT
/channels/{id}/permissions/{overwrite}`, `{id, type, allow, deny}`, type
0 for a role and 1 for a member, and the bits as decimal strings, one
after another as Discord's client does; the first refusal stops the
rest. Discord checks each against what the ones before it left, and a
denied View Channel takes Manage Permissions with it, so those that only
give go first, then this account's own, and @everyone's last: Private
Channel's deny before the account's own allow would lock it out of the
channel halfway. A role or member added from the picker is put at once with nothing
set and shown. Remove, after "Delete Permission Settings", sends `DELETE
/channels/{id}/permissions/{overwrite}`. Sync Now sends `PATCH
/channels/{id}` with the category's `permission_overwrites`, and an empty
one for @everyone if the category has none. Discord sends CHANNEL_UPDATE
after each. The page takes what Discord took at once, and a snapshot from
before that CHANNEL_UPDATE doesn't undo it. Overwrites changed elsewhere
show unless the draft changed the same one. The page holds the
overwrites and the names of the members they're for, which Icebreak asks
the gateway for, only while it's open.

## Two-factor authentication

Discord holds some requests back until this account confirms with
two-factor authentication: moderation in a server that requires 2FA for
it, and an owner's own actions. It answers 401 with code 60003 and a
ticket, `{"mfa": {"ticket": ..., "methods": [{"type": "totp"}, ...]}}`.
Discord's client then shows "Multi-Factor Authentication", turns the
confirmation into a token with `POST /mfa/finish` (`{ticket, mfa_type,
data}`, answered with `{token}`), and sends the request again with the
token in `X-Discord-MFA-Authorization`. It keeps no token: each request
held back asks again.

Icebreak does the same for member moderation (nicknames, roles, timeouts,
kicks, bans, and voice), channel changes and server settings' saves:
`Discord::stepping_up` in `icebreak-discord` runs the request, and on
60003 sends `Live::MfaRequired` and waits for the prompt's answer, then
runs it again inside the token's scope, so whatever asked keeps waiting
for its usual answer. The prompt (`crates/icebreak-app-account/src/mfa.rs`,
`crates/icebreak-rune-settings/src/mfa.rs`)
starts at Discord's first method and lists the rest under "Verify with
something else", as Discord's does: a code from an authenticator app or a
text, six digits; the password; or a backup code, eight to eleven
characters, sent without its dashes, after Discord's warning, "Slow down!
Are you sure?", whose button waits ten seconds each time it shows. A text goes out as its method opens,
with `POST /auth/mfa/sms/send`, and "Resend Code" sends another. A
passkey needs a browser, so Icebreak asks to confirm in Discord's app
instead. A confirmation Discord refuses (60008) leaves the prompt open to
try again; Cancel fails the request, "Two-factor authentication was
cancelled." Requests held back at once each get a prompt, one after
another.

`POST /_control/mfa` has the fake hold these requests back; its comment
gives the codes it takes.
