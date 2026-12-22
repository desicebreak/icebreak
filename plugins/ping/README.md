# Ping

A minimal sample plugin that registers `/ping` and replies `pong`.

## Files

- [`icebreak-plugin.toml`](icebreak-plugin.toml) — manifest declaring `com.example.ping`,
  its entry `plugin.js`, lazy activation on `command`, and the `/ping` command.
- [`plugin.ts`](plugin.ts) — the source, which registers a `command` handler.
- [`plugin.js`](plugin.js) — what `scripts/build-plugins` builds from it, and what
  Icebreak runs.

## Trying it

Add this folder in **Settings → Plugins → Advanced → Load development folder**,
or pick `plugin.js` with **Install a plugin**, then type `/ping` in any
composer. `plugin.js` is committed, so trying it needs no build.
