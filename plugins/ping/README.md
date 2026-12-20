# Ping

A minimal sample plugin that registers `/ping` and replies `pong`.

## Files

- [`icebreak-plugin.json`](icebreak-plugin.json) — manifest declaring `com.example.ping`,
  `entry: "plugin.luau"`, lazy activation on `command`, and the `/ping` command.
- [`plugin.luau`](plugin.luau) — Luau source module exporting `yf_command`.

## Trying it

Add this folder in **Settings → Plugins → Advanced → Load development folder**,
or pick `plugin.luau` with **Install a plugin**, then type `/ping` in any
composer. No build step is required.
