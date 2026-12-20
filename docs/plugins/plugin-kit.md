# Writing a plugin

A plugin is a [Luau](https://luau.org/) source file (`plugin.luau`) and a
manifest (`icebreak-plugin.toml`). No compiler toolchain, cross-target, or build
step is needed: Icebreak reads the `.luau` file directly, compiles it to Luau
bytecode in memory (~0.5 ms), and runs each active plugin inside its own
sandboxed Luau VM.

Type declarations for Luau LSP and editor completion live in
[`plugin-kit/luau/icebreak.d.luau`](../../plugin-kit/luau/icebreak.d.luau) (see
[`plugin-kit/luau/README.md`](../../plugin-kit/luau/README.md)).

## Starting here

Use [cargo-generate](https://github.com/cargo-generate/cargo-generate) to make a
standalone plugin with its manifest, `/hello` command, and Luau type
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
development folder** and type `/hello`. Saving `plugin.luau` or
`icebreak-plugin.toml` reloads the plugin automatically within a second.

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

Four bundled plugins live under [`plugins/`](../../plugins):

- [`ping`](../../plugins/ping): minimal `/ping` command, message event counter,
  and hook pass-through.
- [`extras`](../../plugins/extras): answers `link_open` (Spotify and Steam store
  links open in their apps) and `switcher_rank` (DMs first), puts
  `startup_timing` in the title with `window.set_title`, toasts
  `relationship_*` events, and replaces the channel welcome with a tree that
  shows a picture from the web; its manifest also renames and moves two menu
  rows and sets `message-gap` and `channel-row-height`.
- [`pointer-pal`](../../plugins/pointer-pal): an overlay sprite drawn over the
  window, paced by `ib_input` `overlay_frame` ticks.
- [`socket-echo`](../../plugins/socket-echo): demonstrates `net.socket`
  (`/socket-echo <port>` connects to a local port, says hello, and logs the
  answer after the red first-use dialog).

## A plugin end to end

A Luau plugin returns a table of exported handler functions. The five required
exports are `ib_activate`, `ib_deactivate`, `ib_event`, `ib_hook`, and
`ib_command`; optional UI exports are `ib_input`, `ib_decorate`,
`ib_member_decorate`, `ib_identity`, and `ib_code_block`.

```lua
-- plugin.luau
local M = {}

function M.ib_activate(_payload)
    -- Called when the instance starts or returns from eviction.
end

function M.ib_deactivate()
    -- Optional hand-off state (capped at 256 KiB).
    return nil
end

function M.ib_event(_batch_json)
    -- Events, pending host-call results, timers, and published topics.
end

function M.ib_hook(_request_json)
    return '"unchanged"'
end

function M.ib_command(invocation_json)
    local invocation = ib_json_decode(invocation_json)
    local text = invocation.options and invocation.options.text
    if type(text) ~= "string" or text == "" then
        return ib_json_encode({ failed = "say what to shout" })
    end
    local reply = ib_json_decode(ib_call(ib_json_encode({
        method = "messages.send",
        payload = { body = string.upper(text), reply = true },
    })))
    if reply.ok ~= nil then
        return '"none"'
    end
    return ib_json_encode({ failed = reply.denied or reply.failed or "send failed" })
end

return M
```

`plugin.luau` beside the manifest is what `"entry"` names in
`icebreak-plugin.toml`, and what an install copies into the store.

## Host globals

Every sandboxed VM exposes four host globals before `lua.sandbox(true)` freezes
the environment:

| Global | Purpose |
| --- | --- |
| `ib_call(request_json)` | Synchronous host call (`{ method, payload }`) returning JSON `HostReturn` (`{ ok }`, `{ pending }`, `{ denied }`, `{ failed }`, or `"unsupported"`) |
| `ib_post(request_json)` | Fire-and-forget host call (`log.*` or actions whose answer isn't needed) |
| `ib_json_decode(text)` | Parse JSON using the host's `serde_json` |
| `ib_json_encode(value)` | Serialize a Luau value to JSON (empty table `{}` serializes as `{}`) |

`print(...)` is wired to the plugin's own log ring (visible on its Plugins page)
and never touches the helper's stdout pipe.

## The handlers

| Export | Called when | An error means |
| --- | --- | --- |
| `ib_activate` | The instance is new, or was evicted and came back | The activation failed: a fault, and the plugin is retried on its next trigger |
| `ib_deactivate` | The instance is going away | The hand-off is dropped; the instance goes anyway |
| `ib_event` | A batch of events, finished host calls (`results`), fired `timers`, or `topics` arrives | Logged / faulted depending on error; rest of helper continues |
| `ib_hook` | Before an outgoing message, edit, typing indicator, upload, link open, switcher rank, notification, toast, voice leave, or activity publish | The message goes as it was: hooks fail open unless `"on_failure": "block"` |
| `ib_command` | A person typed one of the plugin's commands | Shown to them as the command's failure |
| `ib_input` | Optional: a menu row, widget button, overlay frame/click, keybind, or sidebar drag/click fired | Logged |
| `ib_decorate` | Optional: decorates a visible message row | Row draws plain |
| `ib_member_decorate` | Optional: marks a member list row | Row draws plain |
| `ib_identity` | Optional: styles a person's name/badge per server | Draws plain |
| `ib_code_block` | Optional: colours a code block | Draws plain |

`ib_activate` runs once per instance and before anything else, so it is where a
plugin reads its storage, asks for its timers, and checks its settings. A
handler that answers with data rather than acting, `ib_hook`, has its answer
checked before it is believed: a `changed` subject replaces the whole subject,
so a plugin that changes one field copies the rest from what it was given.

## Host calls

A plugin acts by calling `ib_call(ib_json_encode({ method = "...", payload = ... }))`.
Every method group and payload shape is documented in [the ABI](abi.md):

- `storage.get`, `storage.set`, `storage.delete`, `storage.list`, `storage.clear`
- `settings.get`, `settings.on_change`
- `http.fetch`, `http.read`, `http.release`
- `timers.after`, `timers.every`, `timers.cancel`
- `app.version`, `app.now`, `log.error`, `log.warn`, `log.info`
- `ui.*`, `overlay.*`, `notify.send`, `clipboard.*`, `open.*`, `files.save`
- `account.*`, `rooms.*`, `messages.*`, `people.*`, `servers.*`, `voice.*`, `discord.*`, `spotify.*`, `uploads.*`, `oauth.*`, `assets.*`, `media.get`, `window.set_title`
- `plugin.call`, `plugin.publish`, `plugin.subscribe`
- Powerful tier: `fs.*`, `net.listen`, `net.respond`, `net.connect`, `net.send`, `net.close`

An unknown method answers `"unsupported"`, which is how a plugin
feature-detects before relying on a newer capability.

### A call that answers later

Most reads (`settings.get`, `storage.get`, `rooms.get`, `messages.get`) answer
inline in the same `ib_call`. Calls that wait on the network, a consent dialog,
or another plugin (`http.fetch`, `plugin.call`, `settings.on_change`,
`files.save`, `net.listen`, `net.connect`, and account calls) return
`{ "pending": { "call": 7 } }` immediately. The worker is released, and when the
answer arrives, the helper delivers it in the next `ib_event` batch under
`batch.results`:

```lua
local waiting_call = nil

function M.ib_event(batch_json)
    local batch = ib_json_decode(batch_json)
    for _, res in ipairs(batch.results or {}) do
        if res.call == waiting_call then
            waiting_call = nil
            if res.answer and res.answer.ok then
                print("forecast arrived")
            end
        end
    end
    for _, ev in ipairs(batch.events or {}) do
        if ev.kind == "message_create" and ev.room == "room-1" then
            local ans = ib_json_decode(ib_call(ib_json_encode({
                method = "http.fetch",
                payload = { method = "GET", url = "https://api.example.com/now" },
            })))
            if ans.pending then
                waiting_call = ans.pending.call
            end
        end
    end
end
```

## The eviction contract

**An instance may vanish between any two calls.** Icebreak evicts idle instances
after five minutes, at once when the window closes to the tray, and when its
memory budget is full. Nothing tells a plugin it is about to go.

Three things follow, and they shape a plugin more than the API does:

- **Module locals are a cache.** Anything that must survive across calls goes in
  `storage`, and a plugin reads it back in `ib_activate`, which is the only
  notice it gets that it was evicted.
- **`ib_deactivate` is a convenience, not a lifeline.** Its answer is handed to
  the next `ib_activate`, and it is capped at 256 KiB, which is far below what
  storage holds. An eviction after a fault or deadline never runs
  `ib_deactivate`.
- **Timers and requests keep an instance alive.** A plugin holding a timer or a
  request in flight isn't idle and isn't evicted under it. The timer belongs to
  the helper rather than the instance, so a repeating one survives eviction and
  wakes the plugin again.

A plugin's storage is the only thing that is certain to survive, and the only
thing counted against its quota. Writes are batched and debounced by the helper,
so a value read back in the same call is what was last written.

## Memory

A plugin's Luau VM memory is capped by `limits.memory_pages` in the manifest
(64 KiB per page; default 256 pages = 16 MiB). The cap is a ceiling, not a
reservation: only live Luau objects cost memory, and Luau's garbage collector
reclaims temporary spikes in place without evicting the instance.

Past the cap, an allocation fails with `out_of_memory`, the instance is
discarded, and the plugin takes a strike. Keep allocations bounded per event,
avoid retaining unbounded history tables in module locals, and stick to the
default page limit unless a plugin genuinely needs more.

A `.luau` source file is capped at 8 MiB (`MAX_MODULE_BYTES`), must be valid
UTF-8 with no NUL bytes, and must compile as Luau syntax without running any
guest code at install time.
