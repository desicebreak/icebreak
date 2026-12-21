# The Luau plugin runtime

Icebreak runs plugins on [Luau](https://luau.org/) embedded through `mlua`
(`crates/icebreak-plugin-host/src/runtime/`).

The choice rests on the empirical comparison in
[Extism (Rust, AssemblyScript) and Luau](../measurements/README.md#extism-rust-assemblyscript-and-luau):
compared to the previous Extism + Wasmtime backend, Luau cuts the helper binary
size delta by **7.3×** (+2.09 MiB vs +15.23 MiB), runs 30 plugins on **1 OS
thread** instead of 32, reclaims temporary memory spikes in-place via GC without
eviction, compiles from source in **0.50 ms** with no on-disk compile cache,
allows Windows Arbitrary Code Guard (ACG) to stay enabled, and runs chat hooks,
events, and host-call crossings **2.6–65×** faster.

## Architecture

- **One sandboxed `Lua` VM per active plugin** (`lua.sandbox(true)`), keeping
  memory limits (`set_memory_limit`), byte-exact accounting (`used_memory`),
  garbage collection, and fault eviction isolated per plugin.
- **Pure VM (no JIT)**. Without runtime code generation, no RWX pages are
  mapped, Windows Arbitrary Code Guard (ACG) stays enabled in the helper
  sandbox (`PROHIBIT_DYNAMIC_CODE_ALWAYS_ON` + `ProcessDynamicCodePolicy`), and
  no on-disk compile cache is needed.
- **Preemptive deadlines via `set_interrupt`**. Each live VM shares an
  `AtomicBool` flag with the scheduler's `CancelToken`; the watchdog sets the
  flag on expiry and the VM aborts at the next loop backedge or call within
  ~0.25 ms.
- **Host-call channel**. `ib_call` and `ib_post` route through the helper's
  host-call rate limiter, synchronous answer waiter, timer tracker, and `kept`
  read cache for settings and storage.

## Guest module contract

A Luau plugin is a single `.luau` source file (referenced by `"entry"` in
`icebreak-plugin.toml`) returning a table of handler functions matching the ABI
names (`ib_activate`, `ib_deactivate`, `ib_event`, `ib_hook`, `ib_command`, and
optionally `ib_input`, `ib_decorate`, `ib_member_decorate`, `ib_identity`,
`ib_code_block`, plus any export called via `plugin.call`).

Host globals exposed inside the sandbox:

- `ib_call(request_json)` → `answer_json` (rate-limited, synchronous or `pending`)
- `ib_post(request_json)` (fire-and-forget log or action)
- `ib_json_decode(text)` / `ib_json_encode(value)` (host `serde_json` helpers)
- `print(...)` (routed to the plugin's log ring, never to helper stdout)

Empty Luau tables (`{}`) serialize as JSON objects (`{}`).

## Running the runtime tests

```sh
nix develop path:./nix --command cargo test --profile fast -p icebreak-plugin-host
```
