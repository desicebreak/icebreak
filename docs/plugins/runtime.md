# The plugin runtime

Plugins run on [QuickJS-NG](https://quickjs-ng.github.io/quickjs/), a JavaScript
interpreter, embedded through `rquickjs`
([`crates/icebreak-plugin-host/src/runtime/`](../../crates/icebreak-plugin-host/src/runtime)).
They are written in TypeScript and built to one script
([writing a plugin](plugin-kit.md)).

What decided the engine and its layout is how long a person waits
([the numbers](../measurements/README.md#luau-and-quickjs)); memory comes after it.

## One VM per plugin

Each active plugin has a QuickJS runtime of its own: its heap, its memory limit,
its deadline and its globals. Three things follow:

- **No plugin waits for another's code.** Two workers run two plugins at once, and
  nothing in one VM takes a lock another needs. A VM shared by all of them would
  use less memory, and a click on one plugin would wait until every other
  plugin's work was done.
- **A fault ends one plugin.** Its VM is dropped whole, and every other goes on.
- **There are no long pauses for collection.** A value is freed when the last
  reference to it goes; only cycles wait for a collection, over that one heap.

## Limits

- **Memory.** The VM's allocator (`heap.rs`) counts every byte and refuses one past
  the manifest's `limits.memory_pages`. That is an `out_of_memory` fault, and the
  count is what the plugin's page shows.
- **Time.** The watchdog sets a flag the interpreter reads as it loops and calls,
  and the call ends there. What a call is charged is
  [its own processor time](host.md#the-two-lanes). One built-in call, such as a
  search through a huge string, runs to its end before the flag is seen: it can
  hold that plugin's worker, and nothing else.
- **No way past it.** A `catch` or `finally` takes no interrupt, but a promise's
  own machinery answers one with a rejection, and a full heap has no room for the
  error. So once the flag is set the VM is given no stack for another call and
  room for that one error (`stop.rs`), and no further promise job starts.
  Without that room QuickJS would also call `abort`, taking the whole helper,
  when the interrupt landed as an async function finished in a full heap.
- **Stack.** 512 KiB, a quarter of the worker thread's, so endless recursion is an
  error the plugin gets and not a crash.
- **Loading.** The helper runs a script's top level once with no host behind it,
  to learn which handlers it registers, and stops it after 250 ms of processor
  time. Host calls made there answer `"unsupported"`: work belongs in `activate`.

An install only parses a script (`check_syntax`). None of it runs before the
person has turned the plugin on.

## What a script has

The language's own built-ins, `icebreak` and `console`
([`prelude.js`](../../crates/icebreak-plugin-host/src/runtime/prelude.js)), and
nothing else: no modules to import, no files, no sockets, no timers, no DOM.
Everything outside goes through [host calls](abi.md#host-calls), which the parent
checks. QuickJS has no JIT, so the helper never needs writable executable memory
and Windows keeps Arbitrary Code Guard on ([the OS sandbox](host.md#the-os-sandbox)).

Icebreak has no package manager in it and reads no `package.json`: a plugin's
review covers one script, and what its author bundled into it is in that file to
be read.

## Running the runtime tests

```sh
nix develop path:./nix --command cargo test --locked --profile fast -p icebreak-plugin-host
```
