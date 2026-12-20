# Plugin test fixtures

Small hand-written Luau modules (`.luau`) used by the helper and integration
tests. Each fixture exercises one corner of the plugin contract — activation,
events, hooks, host calls, deadlines, memory limits, traps, and output
isolation — so the tests prove the real helper and Luau VM enforce every limit.

`crates/icebreak-plugin-host/tests/e2e.rs` loads these through the real
`icebreak-plugins` helper and Luau runtime. `testing/measure_plugins.py` loads
`echo.luau` to measure memory and thread overhead.

| Fixture | What it does | What a test expects |
| --- | --- | --- |
| `echo.luau` | Activates, accepts events, answers hooks `"unchanged"`, answers `/echo` with its input | `Activated`, `EventDone` with no fault, and the same instance answers hooks and commands |
| `spin.luau` | Loops forever in `yf_activate` | `Fault` of kind `Deadline`, and a helper still running |
| `hog.luau` | Allocates until Luau's heap limit refuses | `Fault` of kind `OutOfMemory` |
| `trap.luau` | Raises `error(...)` in `yf_activate` | `Fault` of kind `Trap` |
| `bad_activate.luau` | Returns `false` from `yf_activate` | `Fault` of kind `ActivateFailed` |
| `bad_answer.luau` | Answers `yf_hook` with malformed/invalid data | `Fault` of kind `BadAnswer`, and the hook fails open |
| `slow_host.luau` | Calls `yf_call` with an `http.fetch` the parent answers later | A `Call` frame to the parent, then a `Return` that leaves the worker free |
| `filter.luau` | Answers `yf_hook` with a rewritten draft | `HookDone` carrying that draft, which the send then goes out with |
| `spin_hook.luau` | Loops forever in `yf_hook` | `Fault` of kind `Deadline`, the chain answering without it |
| `settings_hook.luau` | Reads its setting `signature` with `yf_call` inside `yf_hook` and answers a draft whose body is the value | A `Call` for `settings.get`, and once answered, `HookDone` with that value |
| `late_input.luau` | Calls `yf_call` with a `voice.go_live` from `yf_input` | A `Call` answered 600 ms later, past the input's 250 ms, with no fault: host-call wait is Icebreak's time, not guest CPU |
| `stdout.luau` | Calls `print("hello")` on every event | Output is routed to the plugin's log channel; every later pipe frame still reads |

## Folder plugins

- `showcase/` — whole plugin (`plugin.luau`, `icebreak-plugin.json`, `assets/`)
  exercising sound playback, save dialogs, host calls, asset listing, and
  message decorations.
- `controls/` — SpotifyControls-style folder plugin exercising voice panel
  buttons, keybinds, custom sounds, composer attachment buttons, and activity
  host calls.
- `split/` — folder plugin exercising split-pane UI and row interactions.
- `quiet/`, `widgets/`, `word-filter/` — manifest-only fixtures for UI/manifest
  tests without an executable module.

## Checking fixtures

Because Luau plugins run directly from source, there is no build step or hash
record to keep in sync. `scripts/check-plugin-fixtures` (run by `scripts/check`
and CI) verifies that:

- No stray `.wasm` or `.wat` files exist under `testing/plugins/` or `plugins/`.
- Every `.luau` file is non-empty, valid NUL-free UTF-8, and not executable (`0644`).
- Every folder plugin's `icebreak-plugin.json` matches `API_VERSION` and all
  declared `entry`, `icon`, and `assets` files exist.

## Writing a fixture

A Luau plugin module returns a table of exported handler functions (any subset
of `yf_activate`, `yf_deactivate`, `yf_event`, `yf_hook`, `yf_command`,
`yf_input`, `yf_decorate`, `yf_member_decorate`, `yf_identity`,
`yf_code_block`). Globals available in the sandbox are `yf_call(json)`,
`yf_post(json)`, `yf_json_decode(text)`, `yf_json_encode(val)`, and `print(...)`.
See [`docs/plugins/abi.md`](../../docs/plugins/abi.md) for the full contract.
