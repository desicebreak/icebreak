# Writing a plugin

A plugin is a script (`plugin.js`) and a manifest (`icebreak-plugin.toml`). You
write the script in TypeScript, as `plugin.ts`, and [Bun](https://bun.sh/) builds
it to the one file Icebreak reads. Icebreak runs each active plugin in
[a QuickJS VM of its own](runtime.md), and builds nothing itself: commit
`plugin.js` beside its source.

[`plugin-kit/icebreak.d.ts`](../../plugin-kit/icebreak.d.ts) declares everything a
script can reach: `icebreak`, `console`, the handlers with what each is given and
may answer, and the name of every host method. A misspelled method or handler is a
type error.

## Starting here

Use [cargo-generate](https://github.com/cargo-generate/cargo-generate) to make a
standalone plugin with its manifest, `/hello` command, and type
declarations:

```sh
cargo install cargo-generate --version 0.26.1 --locked
cargo generate --git https://github.com/desicebreak/icebreak.git plugin-kit
```

Choose a name and a reverse-DNS plugin id at the prompts. For a non-interactive
start:

```sh
cargo generate --git https://github.com/desicebreak/icebreak.git plugin-kit \
  --name my-plugin --define plugin_id=com.example.my-plugin --no-workspace
```

The same template works locally as `cargo generate --path plugin-kit` from a checkout.
Install the generated folder with **Settings → Plugins → Advanced → Load
development folder** and type `/hello`. In it, `bun run dev` builds `plugin.js` each
time you save `plugin.ts`, and Icebreak reloads the plugin within a second of that
file or `icebreak-plugin.toml` changing. `bun run check` type-checks it.

## The manifest, checked as you type

To catch misspelled keys as you type, configure your editor to validate
`icebreak-plugin.toml` against
[`schemas/icebreak-plugin.schema.json`](../../schemas/icebreak-plugin.schema.json).
You can also put the schema's raw URL in the manifest's `"$schema"` field.
Icebreak ignores that field.

The parser's own rules that are not about one field's shape — a plugin that
depends on itself, two settings with one key, `min` above `max` — stay with
Icebreak, and the schema says so in its `$comment`.

## Examples in this repository

Four bundled plugins live under [`plugins/`](../../plugins). `scripts/build-plugins`
type-checks them and builds each `plugin.js`:

- [`ping`](../../plugins/ping): minimal `/ping` command, message event counter,
  and hook pass-through.
- [`extras`](../../plugins/extras): answers `link_open` (Spotify and Steam store
  links open in their apps) and `switcher_rank` (DMs first), puts
  `startup_timing` in the title with `window.set_title`, toasts
  `relationship_*` events, and replaces the channel welcome with a tree that
  shows a picture from the web; its manifest also renames and moves two menu
  rows and sets `message-gap` and `channel-row-height`.
- [`pointer-pal`](../../plugins/pointer-pal): an overlay sprite drawn over the
  window, paced by `input` `overlay_frame` ticks.
- [`socket-echo`](../../plugins/socket-echo): demonstrates `net.socket`
  (`/socket-echo <port>` connects to a local port, says hello, and logs the
  answer after the red first-use dialog).

## A plugin end to end

The script calls `icebreak.register` once, as it loads, with the handlers it has.
All of them are optional.

```ts
// plugin.ts
const failed = (message: string) => ({ failed: { message } });

icebreak.register({
    command({ options }) {
        const text = options.text;
        if (typeof text !== "string" || text === "") return failed("say what to shout");
        const reply = icebreak.call("messages.send", { body: text.toUpperCase(), reply: true });
        if (reply === "unsupported") return failed("this Icebreak can't send for a plugin");
        if ("denied" in reply) return failed(reply.denied.reason);
        if ("error" in reply) return failed(reply.error.message);
        return "none";
    },
});
```

`plugin.js` beside the manifest is what `"entry"` names in
`icebreak-plugin.toml`, and what an install copies into the store. An `entry` that
isn't a `.js` file is refused.

## What a script can reach

| Global | Purpose |
| --- | --- |
| `icebreak.register(plugin)` | Says what the plugin is: its handlers, and the `exports` other plugins may call |
| `icebreak.call(method, payload)` | A host call. It waits for the answer: `{ ok }`, `{ pending }`, `{ denied }`, `{ error }` or `"unsupported"` |
| `icebreak.post(method, payload)` | A host call whose answer isn't needed. It never waits |
| `icebreak.encodeUtf8(text)`, `icebreak.decodeUtf8(bytes, lossy?)` | Text to bytes and back |
| `console` | `debug`, `log`, `info`, `warn` and `error` write to the plugin's own log, on its page |

There is no `fetch`, no `setTimeout`, no DOM and no Node; `http.fetch` and
`timers.after` are host calls. Handlers aren't `async`, and a promise isn't an
answer: `icebreak.call` waits, and an answer that takes long comes as an
[event](#a-call-that-answers-later).

Code from npm that needs none of those works, because Bun bundles it into
`plugin.js`. It is then part of what a reviewer reads, so prefer a host call or a
few lines of your own.

## The handlers

| Handler | Called when | An error means |
| --- | --- | --- |
| `activate` | The instance is new, or was evicted and came back | The activation failed: a fault, and the plugin is retried on its next trigger |
| `deactivate` | The instance is going away | The hand-off is dropped; the instance goes anyway |
| `event` | A batch of events, finished host calls (`results`), fired `timers`, or `topics` arrives | Logged / faulted depending on error; rest of helper continues |
| `hook` | Before an outgoing message, edit, typing indicator, upload, link open, switcher rank, notification, toast, voice leave, or activity publish | The message goes as it was: hooks fail open unless `"on_failure": "block"` |
| `command` | A person typed one of the plugin's commands | Shown to them as the command's failure |
| `input` | A menu row, widget button, overlay frame/click, keybind, or sidebar drag/click fired | Logged |
| `decorate` | Decorates a visible message row | Row draws plain |
| `member_decorate` | Marks a member list row | Row draws plain |
| `identity` | Styles a person's name/badge per server | Draws plain |
| `code_block` | Colours a code block | Draws plain |

`activate` runs once per instance and before anything else, so it is where a
plugin reads its storage, asks for its timers, and checks its settings. A
handler that answers with data rather than acting, `hook`, has its answer
checked before it is believed: a `changed` subject replaces the whole subject,
so a plugin that changes one field copies the rest from what it was given.

## Host calls

A plugin acts by calling `icebreak.call(method, payload)`.
Every method group and payload shape is documented in [the ABI](abi.md):

- `storage.get`, `storage.set`, `storage.delete`, `storage.list`, `storage.clear`
- `settings.get`, `settings.on_change`
- `http.fetch`, `http.read`, `http.release`
- `timers.after`, `timers.every`, `timers.cancel`
- `app.version`, `app.now`
- `ui.*`, `overlay.*`, `notify.send`, `clipboard.*`, `open.*`, `files.save`
- `account.*`, `rooms.*`, `messages.*`, `people.*`, `servers.*`, `voice.*`, `discord.*`, `spotify.*`, `uploads.*`, `oauth.*`, `assets.*`, `media.get`, `window.set_title`
- `plugin.call`, `plugin.publish`, `plugin.subscribe`
- Powerful tier: `fs.*`, `net.listen`, `net.respond`, `net.connect`, `net.send`, `net.close`

An unknown method answers `"unsupported"`, which is how a plugin
feature-detects before relying on a newer capability.

### A call that answers later

Most reads (`settings.get`, `storage.get`, `rooms.get`, `messages.get`) answer
in the same `icebreak.call`. Calls that wait on the network, a consent dialog,
or another plugin (`http.fetch`, `plugin.call`, `settings.on_change`,
`files.save`, `net.listen`, `net.connect`, and account calls) return
`{ "pending": { "tag": "7" } }` immediately. The worker is released, and when the
answer arrives, the helper delivers it in the next `event` batch under
`results`, whose `call` is that number:

```ts
let waiting: number | undefined;

icebreak.register({
    event({ events, results }) {
        for (const { call, answer } of results) {
            if (call !== waiting) continue;
            waiting = undefined;
            if (answer !== "unsupported" && "ok" in answer) console.log("forecast arrived");
        }
        for (const event of events) {
            if (event.kind !== "message_create" || event.room !== "room-1") continue;
            const asked = icebreak.call("http.fetch", {
                method: "GET",
                url: "https://api.example.com/now",
            });
            if (asked !== "unsupported" && "pending" in asked) waiting = Number(asked.pending.tag);
        }
    },
});
```

## The eviction contract

**An instance may vanish between any two calls.** Icebreak evicts idle instances
after five minutes, at once when the window closes to the tray, and when its
memory budget is full. Nothing tells a plugin it is about to go.

Three things follow, and they shape a plugin more than the API does:

- **Variables are a cache.** Anything that must survive across calls goes in
  `storage`, and a plugin reads it back in `activate`, which is the only
  notice it gets that it was evicted.
- **`deactivate` is a convenience, not a lifeline.** Its answer is handed to
  the next `activate`, and it is capped at 256 KiB, which is far below what
  storage holds. An eviction after a fault or deadline never runs
  `deactivate`.
- **Timers and requests keep an instance alive.** A plugin holding a timer or a
  request in flight isn't idle and isn't evicted under it. The timer belongs to
  the helper rather than the instance, so a repeating one survives eviction and
  wakes the plugin again.

A plugin's storage is the only thing that is certain to survive, and the only
thing counted against its quota. Writes are batched and debounced by the helper,
so a value read back in the same call is what was last written, with
`icebreak.post` too.

## Memory

A plugin's memory is capped by `limits.memory_pages` in the manifest
(64 KiB per page; default 256 pages = 16 MiB). The cap is a ceiling, not a
reservation: only what the plugin holds costs memory, and a value nothing refers
to is freed at once.

Past the cap, an allocation fails with `out_of_memory`, the instance is
discarded, and the plugin takes a strike. Keep allocations bounded per event,
avoid retaining an unbounded history in variables, and stick to the
default page limit unless a plugin genuinely needs more.

`plugin.js` is capped at 8 MiB (`MAX_MODULE_BYTES`), must be valid
UTF-8 with no NUL bytes, and must parse as JavaScript. An install parses it and runs
none of it.
