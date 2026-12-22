# Icebreak changes

This is ssip-client 0.10.2 from crates.io, under its original MIT or
Apache-2.0 license, without its examples, tests and development
dependencies. It speaks Speech Dispatcher's protocol for Speak Message.

Changes, marked `Icebreak:` where the file takes comments:

- `Cargo.toml`: `log` without `max_level_debug` and
  `release_max_level_info`. `log` takes one release limit for the whole
  program, and cros-libva and cros-codecs already set another, so the crate
  as published doesn't build beside them.
- `Cargo.toml`: without `strum`, which nothing uses; `strum_macros` is what
  the source derives from.
- `src/protocol.rs`: the lines sent to the daemon aren't logged, as they hold
  the message being read.
