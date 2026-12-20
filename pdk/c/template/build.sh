#!/bin/sh
# Builds this plugin into `plugin.wasm`, which is what `icebreak-plugin.json`
# names. Nothing but clang is needed: a C plugin asks for no WASI and no SDK.
set -eu
cd "$(dirname "$0")"

# Where the PDK is, from here: the template sits in `pdk/c/template`, and a plugin
# copied out of the repository points this at wherever it keeps `icebreak.h`.
pdk=${ICEBREAK_PDK:-..}
# `plugin.c` includes `../icebreak.h`, so this folder must stay inside `pdk/c`
# unless ICEBREAK_PDK points at a checkout of it.

clang --target=wasm32-unknown-unknown -std=c11 -ffreestanding -nostdlib \
    -O2 -Wall -Wextra -Werror \
    -I"$pdk" \
    -Wl,--no-entry -Wl,--export-memory \
    -o plugin.wasm plugin.c "$pdk/icebreak.c" "$pdk/json.c" "$pdk/freestanding.c"

magic=$(od -An -tx1 -N4 plugin.wasm | tr -s ' ')
if [ "$magic" != " 00 61 73 6d" ]; then
    echo "plugin.wasm: not a wasm module" >&2
    exit 1
fi
echo "plugin.wasm: ok"
