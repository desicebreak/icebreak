# Testing

The plugin system is tested at four levels, because four different things can be
wrong: a guest that breaks the ABI, the helper's ordering and deadlines, the
parent's permissions and network gate, and whether any of it happens at all in a
running Icebreak. Everything runs in the dev shell, with the `fast` profile, as
[the rest of the repository](../development.md) does.

## Standalone starter

From a checkout, run `cargo generate --path plugin-kit --name greeter --define
plugin_id=com.example.greeter --no-workspace` with an output directory outside
Icebreak. Follow the generated README. Check that the root manifest names
`plugin.js` under `"entry"`. Install the project root, then try `/hello name:
Ada`. The starter should show a notice containing `Ada`.

## The `.js` fixtures

`testing/plugins/*.js` are small scripts written by hand, one per way a plugin can
behave. They need no build: the helper compiles each to bytecode in memory as it
loads, and calls the handlers it registers.

| Fixture | What it does | What a test expects |
| --- | --- | --- |
| `echo.js` | `activate` succeeds and does nothing; `event` returns; `hook` answers `"unchanged"` | The bytes a test sent cross the pipe, the scheduler, the runtime and the guest VM |
| `spin.js` | Never leaves `activate` | A `deadline` fault, and a helper still serving afterwards |
| `hog.js` | Allocates strings until its memory limit refuses | An `out_of_memory` fault, with the instance loaded under a small page limit |
| `trap.js` | Throws in `activate` | A `trap` fault, a strike, and the helper carrying on with other plugins |
| `bad_activate.js` | Answers `false` from `activate` | An `activate_failed` fault, and a helper that is still running |
| `bad_answer.js` | Answers its own question where a `HookOutcome` belongs | A `bad_answer` fault, the message going out as it was, and the rest of the chain still running |
| `slow_host.js` | Asks for `http.fetch` in `event` and returns | The call arriving at the parent, its answer arriving as a later event, and another plugin still running while it waits |
| `filter.js` | Answers `hook` with a draft of its own: another room, other text | The chain carrying that draft, and the send going out with it — M4's first exit criterion |
| `spin_hook.js` | Activates, then never leaves `hook` | A `deadline` fault, the chain answering without it, and a helper still serving — M4's second |

`testing/plugins/showcase/` is a plugin to install whole, from a folder:
`plugin.js`, `icebreak-plugin.toml`, and a sound and a picture under `assets`.
Its commands send `audio.play` with its own asset, `files.save`, `voice.state`
and `assets.list`, and its `decorate` answers a line, two marks and a card.
`e2e.rs` runs it through the real helper
(`the_showcase_decorates_and_its_new_calls_reach_the_parent`), and
`scripts/check-plugin-fixtures` validates every fixture and bundled plugin.

The bridge tests in `crates/icebreak-plugins/src/bridge/tests/` are grouped by
behavior. Run a category with `cargo test --profile fast -p icebreak-plugins
bridge::tests::hooks` or narrow the filter to a module such as
`bridge::tests::hooks::sends`.

For the showcase, `host_calls/assets.rs` checks permissions, file save limits
and access to packaged assets by name. `interface/inline_decorations.rs` checks
that a plugin activated by `decorate` can add its own annotation. Styling words
in the original message also requires `messages.read`.

`bridge/decorate_cache.rs` tests the cache itself: one question per
plugin version, text and message, a settings change forgetting a plugin's
answers, and the cap.

`scripts/build-plugins` type-checks the plugins under `plugins/` and the kit's
starter and builds each `plugin.js` from its `plugin.ts`; with `--check`, as
`scripts/check` and CI run it, it fails on one that isn't what its source builds.

## The helper

```sh
cargo test --profile fast -p icebreak-plugin-host
```

That runs the crate's unit tests, which cover the parts that are decisions
rather than guest code: the frame coding, the last report written before a pipe
closes, a log ring that keeps the newest lines and belongs to one plugin, the
runtime's classification of an error against a deadline against running out of
memory, and a hand-off cut on a character boundary.

The scheduler is driven through the `Backend` trait with a fake runtime, so lane
priority, one FIFO mailbox per plugin, deadline firing, strike counting and
admission against the helper's budget are tested without loading a module. That
separation is why `backend.rs` exists: the scheduler decides when and in what
order, and knows nothing about QuickJS.

The fixtures are what `crates/icebreak-plugin-host/tests/e2e/main.rs` drives: it starts
`icebreak-plugins run` on a pair of pipes, says `hello`, loads a fixture, and reads
the frames back, checking the fault kinds and statuses in the table above. Each
test starts its own helper and kills it when it ends, so a scenario that hangs is
that test's problem alone, and every wait has a budget. A deadline test that
passes only because the fixture was never called is a test that says nothing, so
each one also checks that the helper is still serving afterwards.

## The parent

```sh
cargo test --profile fast -p icebreak-core --features plugins plugins
cargo test --profile fast -p icebreak-core --features plugins --test plugins_gate
```

The filter in the first line matches test names, so it runs the plugin modules'
unit tests; the gate's rules are integration tests of their own and need the
second line.

The plugin system is behind the `plugins` feature, so these tests only exist in a
build that has it. They cover the network gate, permissions, grants, the store,
the registry and the crash counter. The gate's tests are the security ones, in
`crates/icebreak-core/tests/plugins_gate/`, one per rule, each refused with a
sentence rather than a status code:

- a request to a name that resolves to a private address, and a redirect that
  does the same on its second hop;
- one to Discord's own hosts;
- one to a host nobody declared and the person hasn't allowed, and one whose
  grant was revoked a moment ago;
- a bare `*` in a manifest, and a host pattern that isn't one;
- a response past the plugin's cap, and a fifth request while four are in flight;
- a loopback address, a port other than the one the manifest named, and a
  `network.local` with no port;
- a header the plugin may not set, and a `User-Agent` that isn't Icebreak's.

The application's side is tested with a fake bridge in
`crates/icebreak-core/src/application/tests.rs`: a send with an intercepting
plugin goes out once, in order, and a chain that fails or runs late lets it go
unchanged.

A hook's budgets are tested where they are enforced, which is two places. In the
helper, `crates/icebreak-plugin-host/tests/e2e/main.rs` sends a chain to
`spin_hook.js` and measures the whole thing from the frame to `HookDone`: the
plugin's own 25 ms, not the chain's 100 and not an activation's two seconds, with
a `deadline` fault against it and the helper still serving afterwards. The same
file times 200 hook exchanges against `echo.js` and 200 JSON round trips of the
same messages, and prints the share JSON is of a hook;
[the measurements](../measurements/README.md#a-hooks-json) record the number and
what it means for MessagePack. In the parent, `plugins_runtime/` runs both M4
scenarios through the real helper: `filter.js` rewrites the text and the
rewritten draft is the answer the send goes out with, and `spin_hook.js` holds
a send for no longer than its budget while the message goes out as it was
written.
`plugins::bridge`'s unit tests cover the rest without a helper: a `block` from a
plugin whose manifest doesn't say `on_failure: "block"` fails open, and a plugin
that asked for `settings.on_change` is answered `pending` and then told of a
change, while one that never asked is told nothing.

What the parent answers itself needs no `.js` fixture, because the helper only
carries the call: `plugins/world/tests.rs`'s tests publish an account, a room list
and a timeline and check the answers, the frame cap and that publishing what
hasn't changed replaces nothing, and `icebreak-plugins`' `bridge/` drives a fake session
to check that a read answers and that a read without its capability is refused
by the name of the one it needs.

Three test binaries run the real helper, which is the only way to see the two
halves agree. Each takes the binary `ICEBREAK_PLUGINS` names, or the one beside
the test binary in its profile's directory, and fails when it finds neither: a
test that ran nothing doesn't pass, and the message it fails with gives the
build command for the profile it needed.

```sh
cargo build --profile fast -p icebreak-plugin-host
for test in plugins_runtime plugins_install plugins_marketplace; do
  ICEBREAK_PLUGINS=$PWD/target/fast/icebreak-plugins \
    cargo test --profile fast -p icebreak-core --features plugins --test $test
done
```

`plugins_runtime/` is the runtime's: a plugin installed in a store receives
`message_create` from the helper, and disabling it ends the helper.
`plugins_install.rs` is the install's: a repository made in a temporary
directory is fetched through a `file://` URL, reviewed, installed, rolled back
and removed, and a second folder claiming an installed id is refused.
`plugins_marketplace.rs` is the registry's: a registry repository and a plugin
repository are both made on disk, read through `file://`, and the catalog is
checked entry by entry while the install is compared with the entry that listed
it.

The Settings → Plugins page itself is checked in `crates/icebreak-rune/src/tests/plugins.rs`: binding the
window gives the page the runtime, and a view handed over while it is open is
what it draws.

## Against the fake Discord

```sh
scripts/test-fake-discord plugins
```

runs the tests against `testing/fake_discord.ts`, whose gateway events are what
the Discord event taps turn into plugin events. The argument is a filter, as it is
for any other area; run it with no filter before the last commit of work on the
plugin bridge or the core's Discord side, which takes about 30 seconds.
`scripts/check` runs `cargo test --workspace`, which builds and tests both plugin
crates, and has steps of its own for `icebreak-core` with the `plugins` feature,
which the workspace build doesn't reach. It doesn't run the fake Discord suite
either.

`scripts/ui-session` runs the app on a private display with screenshots and input,
which is how the Plugins page, a plugin's settings rows and a consent dialog are
looked at rather than asserted.

A test binary of `icebreak-core` links the native media stack, so in the Nix
development shell it needs a 64-bit `libstdc++` on the library path to run at
all: `LD_LIBRARY_PATH=$(dirname "$(gcc -print-file-name=libstdc++.so)"):$LD_LIBRARY_PATH`.
Without it the binary exits before a test starts, with a missing
`libstdc++.so.6`.

## Memory

Use the `measure` profile. On Linux, `measure_plugin_parent` starts a fresh
test process three times for each store size. It reports the time to open
and start the plugin system, the change in private anonymous memory
(`RssAnon`), thread count and CPU ticks over one idle second. It measures
zero, one and ten enabled plugins before activation. For the single plugin,
it also activates and disables it, then samples the parent again after
the helper exits.

`testing/measure_plugins.py` measures the helper separately, from startup
through activation and eviction. Use the same module and number of plugins
when comparing runs.

```sh
nix develop path:./nix --command cargo build --locked --profile measure -p icebreak-plugin-host
nix develop path:./nix --command cargo test --locked --profile measure -p icebreak-core \
  --features plugins --test plugins_runtime measure_plugin_parent -- --ignored --nocapture
python3 testing/measure_plugins.py --helper target/measure/icebreak-plugins \
  --plugin testing/plugins/echo.js --plugins 10 --runs 3
```

## Speed

`crates/icebreak-plugin-host/tests/perf/main.rs` measures what a plugin costs in
time, on the real helper with the OS sandbox on: the start to `Ready`, an
activation, a send hook, a typing hook, a
decoration and a 1 KiB event one at a time at p50 and p99, a thousand of them written
back to back, and what the helper holds and how often it wakes while three
plugins sit idle. `perf/waits.rs` measures one plugin doing ordinary work: a send,
a click, an event, all of them again with 20,000 messages kept, and a click while
another plugin is busy. It is ignored by default and prints a table rather than
asserting a threshold a busy machine could miss:

```sh
nix develop path:./nix --command cargo test --locked --profile measure \
  -p icebreak-plugin-host --test perf -- --ignored --nocapture --test-threads 1
```

`ICEBREAK_PLUGINS` names a copy of the helper to measure, so a before and an
after can be run back to back from one build directory that other builds share.

`crates/icebreak-core/tests/plugins_perf.rs` measures the other side: how long
each call the application makes on its own thread holds it, with nothing
installed and with three plugins, how long a held send and a held typing
indicator take to come back as a notice, how long `open` and `start` take, and
what the helper spends while a screenful of decorated rows scrolls for ten
seconds. It needs the helper built first, as `plugins_runtime` does:

```sh
nix develop path:./nix --command cargo build --locked --profile measure -p icebreak-plugin-host
nix develop path:./nix --command cargo test --locked --profile measure -p icebreak-core \
  --features plugins --test plugins_perf -- --ignored --nocapture --test-threads 1
```
