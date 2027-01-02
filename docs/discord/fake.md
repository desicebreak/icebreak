# The fake Discord

`testing/fake_discord.ts` is the entry point of the fake Discord that every
Discord test, `scripts/ui-session --discord` and the memory measurements run
against: `bun testing/fake_discord.ts --port 18400`. It holds the header
comment that lists the options and controls, and imports the modules of
`testing/fake_discord/`, one for each area, none over 600 lines. The
environment format of `--env` is typed in `testing/fake_discord_env.ts`.

## Where the code is

| Folder | What it holds |
| --- | --- |
| `base/` | The options and fixture ids (`config.ts`), the people and friendships, Alice's settings blob, snowflakes and permission bits, how a user is put on the wire, generated pictures, and JSON and 404 answers (`http.ts`). |
| `chat/` | Members, roles, bans and the audit log, profiles, files, messages and DMs (`messages.ts`; `wire_message.ts` puts one on the wire), threads and the forum, search, and the logs that `GET /_control/...` routes report. |
| `guild/` | The server's roles and permissions, channels, emoji and stickers, settings, the games its members play, the filler servers, READY, presences and the member list. |
| `gateway/` | Gateway sockets and dispatching events, what the client sends on the gateway, and the remote login. |
| `voice/` | Who is in which channel, calls in DMs, the voice server: its UDP socket, RTP, the codecs' keyframes, cameras, streams, the soundboard, and what the client sends on the voice gateway. |
| `app/` | Interactions and slash commands, invites, gifts and scheduled events, GIFs and favourites, showcase posts, and `--env`. |
| `api/` | The REST API: `index.ts` takes a request and offers it to each area's routes in turn, in the order the first match wins. |
| `http/` | The routes outside `/api/v9`: the CDN and pictures, and the `/_control/` routes that tests use to change or ask about the fake. |
| `seed/` | What runs as the fake starts: the history, threads, forum posts, read state, filler servers and `--env`'s content. |
| `server.ts` | `Bun.serve`: upgrades the sockets, serves the API, the pictures and the controls, and hands each socket's messages to `gateway/` and `voice/`. |

A request comes in at `server.ts`, goes to `api/index.ts` if it is under
`/api/v9` and else through the functions of `http/` in turn. Each of those, and
each of `api/`, answers `null` when no route of its own matches, and the next
is tried. Add a route to the function of its area, before any route that would
match it too.

## State and seeding

State lives in the module of its area as exported `const` collections, which
other modules change in place. A `let` that another module assigns has a setter
beside it, `setNitro(...)` for `nitro`, since an import can't be assigned;
reads need none.

The seeds are the only code that runs as a module loads and depends on the
order of the others: each posts into the same maps, and a message's id follows
the order of the posts. Each module of `seed/` imports the one before it, so
that they run in the order of the fixture whoever imports one first. A module
that the seeds import, directly or not, must not import a seed: a function that
reads what a seed made, such as `wireMessage` with the pins, lives in a module
the seeds don't reach (`chat/wire_message.ts`).

## Adding a route or a control

Put a REST route in the function of its area in `api/`, a `/_control/` route in
the matching one of `http/`, and what they keep in the module of its area.
Describe a new option or control in the header comment of
`testing/fake_discord.ts`. A module over 600 lines is split by area, as [AGENTS.md](../../AGENTS.md) says of
every source file. [Adding a feature](adding-a-feature.md) goes through the
layers around the fake.
