# Rune's `rune` crate, patched by Icebreak

This is `crates/rune` of [Rune](https://github.com/anomalyco/rune) at rev
158edb00bcd15de5f28a074ae723ea326960504d, the one the window is pinned to, under
Rune's MIT licence (LICENSE). Icebreak's `Cargo.toml` patches it in over the git
dependency, `[patch."https://github.com/anomalyco/rune"]`, so every other Rune
crate still builds from the git source. `rune android build` takes the Kotlin
host from this folder too.

## What differs from the crate

- `Cargo.toml`: `workspace = true` keys written out from Rune's workspace as of
  that rev (the Rune crates as git dependencies on the same rev, the lints, the
  edition, the licence), because the crate is no longer in Rune's workspace;
  dev-dependencies, examples and tests taken out, and `unused_imports` allowed.
- Left out, as no build of Icebreak reads them: `tests/`, `examples/`,
  `assets/` (fonts other Rune crates' tests embed), the README, the web
  platform (`src/platform/web.rs` and `web/`, `wasm32` only) and the unit test
  files (`*_tests.rs`, `tests.rs`), so its tests don't run here.
  `rustfmt.toml` keeps `cargo fmt` out.

To move to a newer Rune rev: copy `crates/rune` from it again without what is
left out above, write out its `workspace = true` keys, and change `rev` in `Cargo.toml` to
match the rev the workspace uses.
