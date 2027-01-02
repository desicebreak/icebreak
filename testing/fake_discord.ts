// A fake Discord for tests and memory measurements: the gateway and the parts
// of the HTTP API Icebreak uses, with one deterministic server, "Server", that
// mirrors the Matrix fixture (Alice reads #general, Bob posts, three people sit
// in the Lounge voice channel). Run `bun testing/fake_discord.ts --port 18400`,
// then start Icebreak with ICEBREAK_DISCORD_TEST_SERVER=http://127.0.0.1:18400.
// `--env PATH` puts an environment's content in place of all of the below's,
// for demos, promo recordings and screenshots: the account, people with
// their pictures, presences and friendships, DMs and groups, servers with
// their roles, members, categories, channels and topics, history with
// replies, reactions and attached pictures and videos, unread state, and
// voice channels with people in them, one of whom may stream a video file
// with Go Live. PATH is JSON, or a TypeScript module whose default export is
// the env; testing/fake_discord_env.ts describes the format and types it,
// and testing/envs/example.json uses all of it. Media paths are relative to
// the env file; videos need ffprobe and ffmpeg, which convert a streamed one
// once, kept in the system's temporary directory. The seeding options below
// (--extra, --servers, --dms, --images, --channels, --authors, --folders, --name-styles and
// --unread) don't apply, and the controls that act on the fixture's people
// or channels answer 400; those that only report, such as
// /_control/video, still work. Without --env the fixture is as it is here.
// `--extra N` sets how many history messages follow the four fixture ones
// (default 56, 60 in all). `--servers N` adds N - 1 large, quiet servers, as a
// busy account has, for measuring; POST /_control/busy-start makes Bob post
// in their channels ten times a second, and /_control/busy-stop stops him.
// `--folders` puts them in folders in Alice's server list: the first three in
// a red "Games" folder, or as many as `--folder-size N` says, for a big
// folder's menu, the next two in one without a name or colour.
// `--dms N` adds N older DMs, each with a person of its own, every other one
// a friend, as a busy account has. `--images N` attaches a picture of its own
// to every Nth extra history message, for a channel heavy with previews.
// `--channels N` adds text channels room-1 to room-N to "Server", each with 60
// messages, every third with a picture, written in turn by `--authors N`
// people of their own (Bob without it), for a long session across channels.
// `--members N` adds N people, online, to Server's member list, as a busy
// server's first hundred rows are. POST /_control/churn-start takes one of
// them offline or back online ten times a second, each a member list update,
// and /_control/churn-stop stops it. `--member-looks` dresses them, and the
// crowd's posters, as a busy server's people are: name styles, decorations,
// nameplates, server tags, mixed statuses with custom statuses and games,
// every eighth in Mods (with a role icon), and banners on their profiles.
// `--full-profiles` gives Bob a profile with everything a profile can have (his
// two colours, a board, a wishlist, connections, recent activity) and makes
// Dave's private.
// POST /_control/crowd-start makes someone new post in the last of them, or
// in #general, 50 times a second, and /_control/crowd-stop stops them.
// POST /_control/burst?count=N posts N messages, 150 every 10 ms, for
// measuring: every third in #general, from 40 people in turn, every fourth of
// those with a 960x640 picture and every fifth with an embed's picture, each at
// a URL of its own; the rest in room-1.. and the quiet servers' channels. GET
// /_control/burst tells how many it has posted. POST /_control/speakers-start
// makes Bob, Carol and Dave speak a tone without pause in every call Alice is
// in, and /_control/speakers-stop stops them.
// POST /_control/webhook posts as two names on one webhook in #general.
// POST /_control/chat-start makes Bob post in
// #general every 2 s; POST /_control/chat-stop stops him. POST
// /_control/activity-stale says the member list's Activity feed is stale, and
// GET /_control/activity-fetches lists the refresh token of each fetch. POST
// /_control/gallery makes him post three photos in one message. Joining voice
// connects to a voice server here that answers the handshake without DAVE and
// counts the audio each call connection sends: GET /_control/call-audio
// lists it by connection, and GET /_control/voice-audio by SSRC with op 5's
// latest speaking value, and whether it ever said it was speaking. POST /_control/bob-speak makes Bob say two
// seconds of a tone in every call Alice is in. POST /_control/voice-clients?user=ID
// has the voice server tell her calls that ID connected (op 11), or with
// &left that they left (op 13). POST /_control/voice-drop closes her call's voice
// connections with 4015, as a voice server restarting does, for them to
// resume with op 7. Add ?failures=N to reject the first N call reconnect
// handshakes while the voice server restarts, or ?silent to have the server
// stop answering them, heartbeats included, instead. POST
// /_control/stream-drop drops Alice's own stream connections without a close
// frame (?code=N closes with N; ?silent stops answering instead; ?viewer
// drops those of the streams she watches), for her to resume them, and with
// ?refuse refuses the resumes with 4006, for her to identify again; GET
// counts the resumes and identifies since. POST /_control/voice-discovery?off makes the voice
// server ignore UDP address discovery, so that joining fails as a blocked
// network makes it, and without ?off answer again. Each call connection gets an RTCP receiver report about
// its audio every 50 packets, as Discord's voice server sends; POST
// /_control/voice-link?ping=300&loss=7 holds each heartbeat ACK (op 6) back
// 300 ms and reports 7% of the audio lost, and with no parameters sets both
// back to none. POST /_control/discovery-drop?count=2 makes the voice server
// pass over the next two UDP address discovery asks, as if they were lost,
// and GET /_control/discovery-drop counts those lost and answered. POST
// /_control/camera turns Bob's camera on in the call he's in, and with ?off
// off again; ?who=carol or dave turns theirs. Calls
// connected there hear of it with op 12, and get the recording in the codec
// the call decodes first (what GET /_control/call-video lists under
// decodes; ?codec=vp8 sends every camera in VP8, as a sender that insists
// on it, and a bare ?codec= ends that), or, once they ask with op 15, the
// H264 Annex B file FAKE_DISCORD_CAMERA names. Alice's camera
// is decrypted and its frames counted; GET /_control/call-video lists what
// each call connection sent and asked for.
// A Go Live stream's video is decrypted and its frames and keyframes
// counted, and AV1's RTP aggregation and OBU framing are checked too; the
// first H264, H265 or AV1 keyframe decodes with ffmpeg (`decoded`,
// voice/keyframes.ts). GET /_control/video lists what each stream received.
// /_control/voice-move moves Alice's call in the server to another voice
// server, or with ?channel=ID moves her to that channel on another voice
// server, as a member who drags her there does; POST /_control/voice-kick
// disconnects her from voice. GET /_control/voice-primes lists the short
// packets that came before each address discovery, as Drover-style priming
// sends them. GET /_control/voice-identifies lists the tokens voice
// connections identified with. POST /_control/elsewhere has Alice join the
// Lounge on another client, whose session her voice state then names, and
// ends her calls here; ?leave leaves it there. Op 4 with no channel takes
// her out of voice whichever session sent it, as Discord may, so a client
// must not send it for another's call. Joining "Create Room" has a bot move Alice to
// "Alice's room", made the first time, on another voice server; POST /_control/stream-move with a stream key
// moves that stream to another server, and POST
// /_control/stream-viewer?user=bob has Bob watch Alice's stream (&of=carol
// Carol's instead; &stop stops him), as STREAM_UPDATE's viewer_ids tell; with
// &decodes=h264,vp8 his client decodes only those, and Alice's stream switches
// to the most wanted codec every viewer decodes, with op 14, as Discord does,
// and back when he stops. POST /_control/stream-start?user=carol has Carol go
// live as well, in the channel she's in, and with &stop stop. Watching
// Bob's stream, or hers, gets testing/fixtures' recording once the viewer asks for video
// with op 15: VP8 or, after POST /_control/stream-codec with "h264", H264;
// with "h265", "av1" or "vp9", that codec to viewers that decode it, and
// H264 to the rest. The stream sends RTCP sender reports for its picture and
// sound, which comes every 20 ms; POST /_control/stream-lag?ms=500 makes them
// say the pictures lag the sound by that much, and POST
// /_control/stream-jitter?ms=60 holds each sound packet back by up to that.
// POST /_control/stream-recording with a file of testing/fixtures, such as
// stream-h265-pq.h265, streams that one in its codec instead, and an empty
// body the usual ones.
// GET /reporting/menu/message is the menu a report of a message walks, and
// POST /reporting/message files one, which GET /_control/reports lists;
// POST /_control/report-refuse?count=N refuses the next N.
// Alice has a DM with Bob, whose last two messages she hasn't read, and a
// group DM, "Weekend plans", with Bob and Carol. POST /_control/dm makes Dave
// write to her, opening a DM with her the first time, and POST
// /_control/mention makes Bob mention her in #general. #general has a topic
// that mentions Bob, links #general and a page; POST /_control/topic sets
// it to the body, or with none takes it away, and CHANNEL_UPDATE says so. Erin, who shares no
// server with her, sent a message request, and Frank one Discord marked as
// spam; PUT and DELETE /channels/{id}/recipients/@me accept and ignore them,
// and GET /users/@me/message-requests/supplemental-data gives their latest
// messages. Erin also sent her a friend request; see "relationships" below.
// POST /_control/call makes Bob call her; see "DM calls" below.
// Bob and Carol are her friends; POST /users/@me/channels opens a DM, as with
// Carol, whom she has none with yet, or with several people makes a group DM,
// and PUT /channels/{id}/recipients/{user} adds someone to a group.
// GET /channels/{id}/messages/pins lists a channel's pins: Bob's welcome in
// #general, his question in his DM and Carol's in the group. PUT and DELETE
// /channels/{id}/messages/pins/{message} pin a message and unpin it, which
// takes Pin Messages in "Server", as Alice's Crew role gives; pinning posts
// Discord's notice, and both send MESSAGE_UPDATE and CHANNEL_PINS_UPDATE.
// GET /users/@me/mentions lists the messages that mentioned her, newest
// first: 1 to 100 with `limit`, before a message with `before`, in one server
// with `guild_id`, and with role and @everyone mentions as `roles` and
// `everyone` say. GET /users/@me/saved-messages lists her bookmarks and
// reminders, and PUT and DELETE /users/@me/saved-messages/{channel}/{message}
// save one, with or without `due_at`, and forget it, with
// SAVED_MESSAGE_CREATE and SAVED_MESSAGE_DELETE; GET /_control/saved-messages
// lists what was sent.
// GET /channels/{id}/messages/search finds a DM's messages by their text, 25 at
// a time, and GET /guilds/{id}/messages/search a server's, in the channels
// channel_id names or in all of them; both take author_id, mentions, has
// (has=poll among them, -link without links), author_type, link_hostname,
// attachment_extension, attachment_filename, min_id, max_id, pinned and
// sort_by/sort_order too. The first search of each DM or server answers
// 202 with Retry-After: 1, as Discord's does while it indexes it. GET
// /_control/searches lists each search's query string, oldest first.
// POST /_control/typing makes Bob start typing in #general, or with ?dm in
// his DM; GET /_control/typed lists the channels Alice said she was typing in.
// GET /channels/{id}/messages takes `before`, `after` or `around` a snowflake,
// with `limit`; GET /_control/history lists each such request's query, oldest
// first, and POST clears the list.
// GET /_control/acks lists Alice's read acknowledgements, oldest first: each
// request's channels, several for POST /read-states/ack-bulk.
// GET /_control/manual-acks lists her manual ones, Mark Unread's, oldest
// first: each one's channel_id, message_id and mention_count, which
// MESSAGE_ACK sends back with `manual`.
// POST /_control/react makes Carol add or take back a reaction on the newest
// message in #general.
// POST /_control/poll makes Bob post a poll in #general that Carol and Dave
// voted in, for one answer, or with ?multi several; with ?alice it's Alice's,
// and with ?closed its time ran out. It answers with the message's id. POST
// /_control/poll-vote?answer=N makes Carol vote for an answer of the newest
// poll, or take her vote back, and GET /_control/poll-votes lists Alice's
// votes. Alice may post polls, which GET /_control/polls lists as she sent
// them. Votes, ending a poll and its voters answer as
// Discord's do, with MESSAGE_POLL_VOTE_ADD and _REMOVE, and once a poll ends,
// a MESSAGE_UPDATE and a "poll closed" notice (type 46).
// GET /users/{id}/profile answers for everyone: Bob has a bio, pronouns, a
// banner, a server bio and three badges, Carol a banner colour, and the rest
// nothing more; Status Bot's says it's a bot. Friendships began at JOINED_AT,
// as `since` on each relationship says. GET /users/{id}/badges gives Bob's playing time its level,
// GET /_control/badge-reads counts those requests, and /assets/content/ serves
// the level's SVGs.
// Bob's Factorio has two Rich Presence buttons, "Join the factory" and "Mod
// list", whose labels alone his presence carries, with its session_id, as
// others' presences mostly come. GET
// /users/{id}/sessions/{session}/activities/{application}/metadata answers
// both addresses for his session's Factorio, and 204 with nothing for any
// other; GET /_control/activity-metadata-reads counts those requests.
// POST /_control/components makes Discord's own account write Alice a
// notice made of components (IS_COMPONENTS_V2), as it writes its notices:
// a container with a heading, a picture, sections beside a thumbnail and a
// link button, gaps and buttons. Status Bot posts in #general a message with
// buttons and a menu under its text, and one of components outside a
// container, with a gallery of its attachments and a file. It answers with
// the notice's id.
// POST /_control/forwarded-card makes Status Bot show a post from another site in
// the group DM, or ?from=ID, as link bots do (Markdown with custom emoji, a
// picture, buttons with emoji), and Carol forward it to #general, or ?channel=ID.
// POST /_control/unlooked-reply?channel=ID&to=ID makes Bob reply to a message
// in a channel, live and in its history without `referenced_message`, as when
// Discord didn't look the original up, and answers with the reply's id.
// POST /_control/embeds makes Bob post an article link, whose preview arrives
// a moment later in a MESSAGE_UPDATE as Discord's does, a YouTube link and a
// GIF link, and a bot post a card with fields; their pictures come from
// /external/, standing in for Discord's media proxy. They go to #general, or
// with ?channel=ID to that channel or thread. PATCH /channels/{id}/messages/{id}
// also accepts `flags` (for Alice's own messages, or others' in a server channel
// when Alice has MANAGE_MESSAGES), clearing embeds when SUPPRESS_EMBEDS (4) is
// set without setting `edited_timestamp`.
// A server voice channel's session starts as its first person joins and ends
// as its last leaves, which VOICE_CHANNEL_START_TIME_UPDATE says; the Lounge's
// started 47 minutes before the fake did. Op 43 answers CHANNEL_INFO with the
// server's voice channels and the fields asked for, `voice_start_time` and a
// `status` that's always null, and GET
// /_control/channel-info lists the servers it was asked about.
// The soundboard: GET /soundboard-default-sounds gives six of Discord's own,
// and op 31 "Server"'s two, Bob's laugh with :talk: and Carol's applause.
// POST /channels/{id}/send-soundboard-sound plays one in the call Alice is in,
// as Discord checks (not deafened or server muted, a server's sound only in
// its channels without Nitro), sending everyone VOICE_CHANNEL_EFFECT_SEND; GET
// /_control/soundboard-sends lists what she sent. The CDN's
// /soundboard-sounds/ serves Discord's as testing/fixtures' MP3 tone and the
// server's as its Ogg one. POST /_control/soundboard-play?user=bob&sound=ID
// has someone play one where they are in voice, the applause unless named,
// and POST /_control/soundboard-add?name=Bell adds a sound to "Server", with
// GUILD_SOUNDBOARD_SOUND_CREATE. Alice's favourite sounds, the applause and
// the airhorn, are in /users/@me/settings-proto/2; her soundboard volume and
// join sounds in GET /users/@me/settings-proto/1, none set to start with. POST
// /channels/{id}/custom-call-sounds, as she joins a call with Nitro, plays
// the join sound her settings give for its server, or for every server, to
// the others there; GET /_control/custom-call-sounds lists those she asked
// for.
// The server has two custom emoji, :talk: and the animated :party:, served
// from /emojis/ (:party: as WebP alone, as one uploaded so is), and three stickers from /stickers/: Wave, the GIF Bounce and
// Lottie. GET /sticker-packs lists Discord's default packs, whose stickers
// come from /stickers/ too, so the sticker picker has both. `--nitro` gives
// Alice Nitro,
// so every server's emoji are hers to use, and `--cdn-delay MS` makes each
// emoji and sticker take that long, as a round trip to the real CDN does.
// POST /_control/cdn-faults?next=503,cut has the next request for an attached
// file answered 503 and the one after stop halfway.
// GET /guilds/{id}/top-emojis ranks "Server"'s custom emoji, the newest first,
// and GET /_control/top-emoji-asks lists the servers asked about.
// POST /_control/showcase makes
// Bob post a spoiler, custom emoji, stickers, a GIF, a spoilered picture and a reply
// to the start of #general's history, and Alice block Dave, who then posts.
// GET /guilds/{id}/preview answers what the card of one of its emoji shows:
// its partial guild object, with how many members it has and how many are
// around.
// /gifs/trending, /gifs/trending-gifs, /gifs/search and /gifs/suggest find
// ten GIFs, made by testing/make-gif-fixtures and served from /_gifs/; a
// search for "nothing" finds none. GET /_control/gif-selects lists what POST
// /gifs/select reported. Alice's favourite GIFs, two to start with, are in
// /users/@me/settings-proto/2, with the places she used, and a sent GIF's
// page unfurls into a gifv embed a moment later, a direct link to a GIF's
// file into an image embed.
// Alice's custom status, "Testing Icebreak", is in her settings; PATCH
// /users/@me/settings-proto/1 replaces each top-level field it sends, and GET
// /_control/presence shows the presence her session last sent with op 3, GET
// /_control/settings her settings as GET /users/@me/settings-proto/1 gives them,
// and how many times that was asked. It also returns `writes`, each submitted
// settings-proto/1 patch. POST /_control/settings with {settings: base64} simulates
// another client's partial update; {reject_next: true} rejects the next PATCH.
// POST /_control/other-session brings her phone online playing a song, with
// SESSIONS_REPLACE. POST /users/@me/relationships sends
// a friend request by username: Frank takes none, and unknown names fail.
// Erin's request is a stranger's (`stranger_request`), which PUT accepts only
// with `confirm_stranger_request`, as Discord's client confirms one; without it
// it answers 80013.
// From a DM's menu, PUT /users/@me/relationships/{id} with type 2 blocks,
// DELETE ends a friendship or block, PUT and DELETE .../{id}/ignore ignore and
// stop, and PATCH gives a friend a nickname. GET
// /_control/relationship-changes lists each PUT and DELETE on
// /users/@me/relationships/{id}, oldest first: its method, the user, the
// body's type or null, and the location its X-Context-Properties named.
// GET and PUT /users/@me/notes/{id} read and write Alice's note on someone, GET /_control/note-reads counts the
// reads, POST /_control/note-elsewhere?user=ID&note=TEXT changes a note as
// another of her clients does, DELETE /channels/{id} closes a DM
// or leaves a group, and GET /_control/group-leaves lists each group left
// with its `silent` query as sent, and PATCH /users/@me/guilds/@me/settings mutes and unmutes DMs. PATCH
// /users/@me/guilds/{id}/settings changes her notification settings for a
// server and its channels, and USER_GUILD_SETTINGS_UPDATE says so; PATCH
// /users/@me/guilds/settings changes several servers' at once, as Discord's
// client pins a channel to the top with its override's flags and Icebreak's
// folder menu changes all of a folder's servers. POST
// /channels/{id}/invites makes an invite to a channel of "Server" or of a
// `--servers` filler, which @everyone may, as on Discord, and GET
// /_control/invites lists them, each with the location its
// X-Context-Properties named, as Invite to Server's does.
// Alice's Crew role may manage channels: POST /guilds/{id}/channels makes a
// channel or category in "Server", and GET, PATCH and DELETE /channels/{id}
// read, change and delete one, each with its CHANNEL_ event. Deleting a
// category leaves its channels outside any, as Discord does. PATCH
// /guilds/{id}/channels moves channels and categories, as dragging them in
// the channel list does, and GET /_control/channel-moves lists each body
// sent. DELETE
// /users/@me/guilds/{id} leaves "Server", owned by Bob, with GUILD_DELETE and
// GUILD_MEMBER_REMOVE, and READY leaves it out until POST /_control/rejoin
// brings her back with its GUILD_CREATE. So does joining by an invite: GET
// /invites/{code} resolves one Alice made, or "server", which lands in
// "Server"'s #general as a vanity code would, and POST /invites/{code} joins
// from her gateway session. GET /_control/invite-joins lists each join with
// its X-Context-Properties and session. POST /_control/invite-captcha makes
// the next join ask for an hCaptcha, as the QR ticket's does, and POST
// /_control/invite-form makes it answer that the server has a form to fill
// in first.
// Managing a server: Server Settings' AutoMod, Access, Community and Server
// Template on "Server", each with Manage Server. GET and POST
// /guilds/{id}/auto-moderation/rules list and make its AutoMod rules, one of
// mentions and one of words to begin with, and PATCH and DELETE change and
// delete one; a rule past Discord's documented limits is refused. PATCH
// /guilds/{id}/member-verification sets the rules form, its `enabled` turning
// MEMBER_VERIFICATION_GATE_ENABLED on or off. PATCH /guilds/{id}/profile takes
// `visibility`, and PATCH /guilds/{id} the features COMMUNITY and
// DISCOVERABLE (with Administrator), `owner_configured_content_level`, and
// Community's channels and `preferred_locale`; "1" as `rules_channel_id` makes
// #rules, and as `public_updates_channel_id` #moderator-only. GET /guilds/{id}/discovery-requirements says "Server" is too small.
// /guilds/{id}/templates makes, syncs (PUT) and deletes its one template, which
// POST /_control/template-dirty puts behind the server.
// GET /guilds/{id}/onboarding returns a server's onboarding prompts and
// POST/PUT /guilds/{id}/onboarding-responses records Alice's answers and
// dispatches GUILD_MEMBER_UPDATE with COMPLETED_ONBOARDING; GET
// /_control/onboarding-responses lists them. GET
// /guilds/{id}/member-verification returns the rules form and PUT
// /guilds/{id}/requests/@me records the submission and clears `pending` via
// GUILD_MEMBER_UPDATE; GET /_control/member-verifications lists them.
// Settings' Connected Apps: GET /users/@me/connections lists Alice's linked
// GitHub and Steam accounts, PATCH /users/@me/connections/{type}/{id}
// changes `visibility` or `show_activity` and DELETE unlinks one, each
// dispatching USER_CONNECTIONS_UPDATE; GET /connections/{type}/authorize
// answers where to sign in. GET /oauth2/tokens lists the apps she authorized
// and DELETE /oauth2/tokens/{id} takes one back. GET
// /_control/connection-changes lists each change, oldest first: its method,
// the path and the body.
// Authorizing Alien App from its link previews and authorizes the same
// way: GET /oauth2/authorize shows it, POST /oauth2/authorize makes it and
// answers the `location` to go to next, and GET
// /_control/oauth-authorizations lists each one with the query it came with.
// Status Bot's buttons and menu under its deploy message (POST
// /_control/components) answer POST /interactions as an app does through
// Discord: Alice's click (type 3) or form (type 5) is taken with 204 once its
// session_id is her gateway session's and its application_id Status Bot's,
// then INTERACTION_CREATE with her nonce, and by the control's custom_id:
// "ok" (Approve) and the "environment" menu INTERACTION_SUCCESS and a
// MESSAGE_UPDATE of the message (callback 7), "form" (Write notes)
// INTERACTION_MODAL_CREATE with a text display, a text input and a select
// menu, "survey" (Take survey) one with Markdown text, a radio group, a
// checkbox group, a file upload and a checkbox, each label described, and
// "checks", a menu of up to three options with emoji, as "environment"
// does, "fail" (Roll back) INTERACTION_FAILURE with reason 1, and "slow"
// (Check later) nothing, as an app that never answers. Submitting the form
// gives INTERACTION_SUCCESS and an ephemeral MESSAGE_CREATE (flag 64, no
// guild_id) of what was entered, a file upload's files by name, which
// history leaves out. Alice's commands to Status Bot
// (type 2, by data.name; files uploaded first and named in
// data.attachments by uploaded_filename, each option's or file upload's
// value its index as a number) answer as an app does, each answer
// a type 20 message with interaction_metadata (its name with subcommands, as
// "config set") and the deprecated interaction: "ping" "Pong!", "echo" an "is
// thinking…" message (flag LOADING, 128, no content) that a MESSAGE_UPDATE
// fills in a second later with text repeated times, "upload" the name and
// size of the file its option names (INTERACTION_FAILURE without it),
// "secret" an ephemeral answer, and any other "Ran /name.". Her message
// command Quote (data.type 3) answers with a type 23 message replying to its
// target_id, quoting it, and her user command Wave (data.type 2) with a type
// 23 message waving at its target_id; either without a target_id, or with a
// message that isn't in the channel, gets INTERACTION_FAILURE. Her
// autocompletes (type 4) get APPLICATION_COMMAND_AUTOCOMPLETE_RESPONSE with
// the choices that start with the focused value, a second late for "sl".
// GET /_control/interactions lists each body Alice sent, oldest first, with
// the files a command carried as `files`.
// Apps' commands are in three indexes (see "Commands"): "Server"'s, GET
// /guilds/{id}/application-command-index, lists Status Bot's /ping, /echo
// (text, times 1-5), /pick (colour, from choices), /find (query, which
// autocompletes), /upload (a file), /admin (for administrators, which Alice
// isn't) and /config set|get, with its message command Quote and user
// command Wave, all off in #ideas; GET /users/@me/application-command-index
// lists Notes' /note, an app Alice installed for herself; a DM's or group
// DM's, GET /channels/{id}/application-command-index, lists none. GET
// /_control/command-index-fetches lists each index fetched, as
// `guilds/{id}`, `channels/{id}` or `users/@me`, oldest first, and POST
// /_control/commands-changed sends GUILD_APPLICATION_COMMAND_INDEX_UPDATE
// for "Server", with the index's version moved on.
// A gift of Nitro from Bob resolves and redeems the same way: GET
// /entitlements/gift-codes/{code} shows it, POST .../redeem redeems it
// once and sends ENTITLEMENT_CREATE and GIFT_CODE_UPDATE, and GET
// /_control/gift-redeems lists each redemption. Gift AbCdEfGhIjKlMnOp needs
// a payment source.
// A scheduled event in "Server"'s Lounge, which READY lists, resolves from
// its link the same way: GET /guilds/{id}/scheduled-events/{id} shows it,
// counting the interested only with ?with_user_count=true, GET
// /users/@me/scheduled-events?guild_ids={id} says whether Alice is
// interested, and PUT (with its {response}) or DELETE on its users/@me
// changes that. GET /_control/event-interest lists each change with the
// response the PUT sent.
// Linking by QR code goes through a remote login gateway at /remote-auth/, as
// remote-auth-gateway.discord.gg speaks it. POST /_control/qr-scan scans the
// code shown as Alice, /_control/qr-confirm confirms it (?close also ends
// the gateway connection), /_control/qr-cancel
// says no, and /_control/qr-expire ends the code as the real one does after
// two minutes. POST /_control/qr-captcha makes the next ticket's trade ask
// for an hCaptcha, as Discord does of a login it doesn't trust, until a try
// brings X-Captcha-Key "solved" with the rqtoken and session it was given.
// Add ?twice to ask for a second challenge with different request data.
// Add ?reject to reject the ticket after its challenges are answered.
// Start Icebreak with ICEBREAK_DISCORD_TEST_UNLINKED=1 to link. POST
// /auth/logout ends the session, and GET /_control/logouts counts them.
// Signing in by password takes alice@example.com or +15555550100 with
// "fake-password-for-tests": GET /experiments gives the fingerprint, POST
// /auth/login answers with the login or what it asks for first, and
// /auth/mfa/{totp,sms,sms/send,backup}, /phone-verifications/{verify,resend}
// and /auth/authorize-ip finish it. Codes are 123456 (authenticator, which
// also takes the backup code), 654321 (text), abcd1234 (backup) and 246810
// (new location by phone). POST /_control/password-login takes
// {mfa: [ways], webauthn, location: "email"|"phone", captcha, limit, limitCodes,
// account: "suspended"|"disabled"|"deletion"|"blocked"} for the next tries;
// /_control/password-login-email opens the emailed link, and GET
// /_control/password-logins lists what was sent, without passwords.
// A gateway session whose connection drops resumes with op 6, getting the
// events it missed; a close with 1000 or 1001 ends it instead. POST
// /_control/gateway-reconnect sends op 7, and GET /_control/sessions counts
// identifies and resumes. A second login, icebreak-test-token-two, is Bea: the
// API and gateway take it beside Alice's and answer as Bea (id
// 1400000000000000099), who sees the same server, for the account switcher.
// POST /_control/refresh-token with a token ends
// the session with op 9, and the READY after it refreshes the login to that
// token in auth_token, as Discord does; from then on only that token works.
// The API sets a device cookie, as Discord's does, and
// GET /_control/cookies counts how often it was set and sent back.
// GET /_control/list-requests counts member list subscriptions. POST
// /_control/slow with a number of milliseconds slows history, attachments
// and links' pictures, to show loading states.
// POST /_control/clip makes Bob attach clip.mp4, six seconds with sound, and
// link a post whose card plays a video, as vxtwitter's do; Carol forwards
// the clip. They go to #general, or with ?channel=ID to that channel or thread.
// POST /_control/voice-message makes Bob send a voice message, the two
// seconds of testing/fixtures/voice-tone.ogg, to #general or ?channel=ID.
// POST /_control/sounds makes Bob attach sound files, which play in their
// cards: an MP3, an Ogg and a three-second WAV, to #general or ?channel=ID.
// POST /_control/bob-away makes Bob idle with a custom status,
// /_control/bob-mobile puts him online on his phone alone, and
// /_control/bob-offline takes him offline.
// Alice has the Crew role, which only she has. `--unread N` sets how many of
// #general's newest messages she hasn't read (default 5). POST
// /_control/mentions makes Bob mention her in #general every way Discord
// highlights for her, and two ways it doesn't: by name, through Crew, with
// @everyone and @here, in a reply to her message, then through Mods, which
// she lacks, and not at all. POST /_control/lounge-chat makes Bob write in
// the Lounge voice channel's chat, mentioning her.
// #general has a thread, "Plans", started from Bob's welcome, which Alice is
// in and has read. POST /_control/thread-reply makes Carol write in it; POST
// /_control/thread-start makes Bob start "Movie night" without a message,
// which Alice isn't in, with its notice in #general and his first message in
// it; POST /_control/thread-archive archives "Plans", and with ?open opens it
// again. Writing in a thread adds Alice to it, as Discord does. #general has
// other threads too: "Book club", which Alice isn't in, a private one she
// can't see, and 30 older, archived ones. Subscribing to the server with
// `threads` sends THREAD_LIST_SYNC with its active threads and each one's
// newest message, and GET /channels/{id}/threads/search lists a channel's
// threads, as Discord's list of threads asks; GET /_control/thread-searches
// lists each search's query. POST /channels/{id}/messages/{id}/threads and
// POST /channels/{id}/threads start threads as Discord does, with
// THREAD_CREATE, THREAD_MEMBERS_UPDATE adding Alice, the message's
// MESSAGE_UPDATE and the THREAD_CREATED notice; GET /_control/thread-creates
// lists each body sent. POST /channels/{id}/thread-members/@me, as Discord's
// client joins a thread (the docs say PUT, which works too), and DELETE,
// which leaves it, answer as Discord does; GET /_control/thread-members
// lists each request's method and `location`.
// #ideas is a forum, whose posts are threads with tags: Bob's welcome,
// pinned; Carol's dark theme idea, which Alice is in, with reactions and
// replies; Dave's crash report, with a screenshot; Bob's newest, which Alice
// never opened, posted after she last read the forum; and three older,
// archived ones. A post's first message has its id. POST
// /channels/{id}/post-data gives posts' first messages, as Discord's client
// asks for its cards, and GET /_control/post-data lists each request's ids;
// searching a forum's threads gives theirs too. POST /_control/forum-post
// makes Carol post in it. POST /channels/{id}/threads?use_nested_fields=true
// posts in it, as Discord's client does; POST /_control/forum-require-tag
// (?off) sets whether a post must take a tag.

// The code is in testing/fake_discord/, a module for each area: base/ (options, people,
// settings), chat/, guild/, gateway/, voice/, app/, api/ (the REST routes) and http/
// (the control routes and the CDN). Importing them runs them; the modules of seed/ run
// in the order the fixture is built, and server.ts starts the server last.
import "./fake_discord/base/config.ts";
import "./fake_discord/base/users.ts";
import "./fake_discord/base/settings.ts";
import "./fake_discord/base/ids.ts";
import "./fake_discord/base/looks.ts";
import "./fake_discord/base/images.ts";
import "./fake_discord/base/http.ts";
import "./fake_discord/chat/members.ts";
import "./fake_discord/chat/profiles.ts";
import "./fake_discord/chat/files.ts";
import "./fake_discord/chat/messages.ts";
import "./fake_discord/chat/history_inputs.ts";
import "./fake_discord/chat/threads.ts";
import "./fake_discord/chat/forum.ts";
import "./fake_discord/chat/request_logs.ts";
import "./fake_discord/voice/voice_state.ts";
import "./fake_discord/gateway/gateway.ts";
import "./fake_discord/guild/permissions.ts";
import "./fake_discord/guild/channels.ts";
import "./fake_discord/guild/expressions.ts";
import "./fake_discord/guild/guild.ts";
import "./fake_discord/guild/fillers.ts";
import "./fake_discord/guild/presence.ts";
import "./fake_discord/guild/member_looks.ts";
import "./fake_discord/gateway/remote_auth.ts";
import "./fake_discord/voice/voice_types.ts";
import "./fake_discord/voice/recordings.ts";
import "./fake_discord/voice/soundboard.ts";
import "./fake_discord/voice/speakers.ts";
import "./fake_discord/voice/cameras.ts";
import "./fake_discord/voice/streaming.ts";
import "./fake_discord/voice/rtp.ts";
import "./fake_discord/voice/codecs.ts";
import "./fake_discord/voice/udp.ts";
import "./fake_discord/voice/rooms.ts";
import "./fake_discord/voice/calls.ts";
import "./fake_discord/voice/voice_gateway.ts";
import "./fake_discord/gateway/client_messages.ts";
import "./fake_discord/app/interactions.ts";
import "./fake_discord/app/commands.ts";
import "./fake_discord/app/invites_events.ts";
import "./fake_discord/app/gifs.ts";
import "./fake_discord/app/frecency.ts";
import "./fake_discord/app/external.ts";
import "./fake_discord/app/posts_embeds.ts";
import "./fake_discord/app/posts_components.ts";
import "./fake_discord/app/env.ts";
import "./fake_discord/http/diagnostics.ts";
import "./fake_discord/chat/wire_message.ts";
import "./fake_discord/chat/search.ts";
import "./fake_discord/chat/thread_notices.ts";
import "./fake_discord/guild/channel_list.ts";
import "./fake_discord/guild/guild_wire.ts";
import "./fake_discord/guild/ready.ts";
import "./fake_discord/guild/member_list.ts";
import "./fake_discord/seed/members.ts";
import "./fake_discord/seed/history.ts";
import "./fake_discord/seed/threads.ts";
import "./fake_discord/seed/forum.ts";
import "./fake_discord/seed/read_state.ts";
import "./fake_discord/seed/voice.ts";
import "./fake_discord/seed/fillers.ts";
import "./fake_discord/seed/member_list.ts";
import "./fake_discord/seed/env.ts";
import "./fake_discord/api/index.ts";
import "./fake_discord/api/server_settings.ts";
import "./fake_discord/api/server_expressions.ts";
import "./fake_discord/api/soundboard_profiles.ts";
import "./fake_discord/api/profile_tabs.ts";
import "./fake_discord/api/messages.ts";
import "./fake_discord/api/threads_and_reads.ts";
import "./fake_discord/api/account.ts";
import "./fake_discord/api/channels.ts";
import "./fake_discord/api/moderation.ts";
import "./fake_discord/api/calls_invites.ts";
import "./fake_discord/api/server_people.ts";
import "./fake_discord/api/events_commands.ts";
import "./fake_discord/http/pictures.ts";
import "./fake_discord/http/control_account.ts";
import "./fake_discord/http/control_voice.ts";
import "./fake_discord/http/control_server.ts";
import "./fake_discord/http/cdn.ts";
import "./fake_discord/http/control_posts.ts";
import "./fake_discord/http/control_inspect.ts";
import "./fake_discord/http/control_load.ts";
import "./fake_discord/server.ts";
