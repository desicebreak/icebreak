# Icebreak Luau plugin kit

Icebreak plugins are plain Luau source files (`.luau`). The host compiles them
directly into sandboxed Luau bytecode — no external toolchain or build step is
required.

## Module shape

A plugin's entry module (by convention `plugin.luau`, declared as `"entry"` in
`icebreak-plugin.toml`) evaluates to a table of handler functions:

```luau
--!strict
local M = {}

function M.ib_activate(_raw: string)
    return nil
end

function M.ib_command(raw: string): string
    local req = ib_json_decode(raw)
    return ib_json_encode({ text = "pong" })
end

return M
```

## Globals

Before entering the sandbox (`lua.sandbox(true)`), Icebreak exposes:

- `ib_call(json: string) -> string`: Synchronous host call (`HostCall` JSON -> `HostReturn` JSON).
- `ib_post(json: string)`: Fire-and-forget host call.
- `ib_json_decode(text: string) -> any`: Parses JSON into Luau tables/primitives.
- `ib_json_encode(value: any) -> string`: Encodes a Luau value to JSON. Note: an empty Luau table `{}` encodes as a JSON object `{}`; emit literal `"[]"` when an empty JSON array is required.
- `print(...)`: Routes log lines to the plugin's log channel (never touches stdout).

See [`icebreak.d.luau`](icebreak.d.luau) for `luau-lsp` type declarations and
[`docs/plugins/abi.md`](../../docs/plugins/abi.md) for the full contract.
