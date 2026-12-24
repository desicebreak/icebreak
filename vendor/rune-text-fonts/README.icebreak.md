# Icebreak system fonts from the Nix store

This is `crates/rune-text-fonts` of [Rune](https://github.com/anomalyco/rune) at
rev 158edb00bcd15de5f28a074ae723ea326960504d, the one the window is pinned to,
under Rune's MIT licence (LICENSE) and the OFL-1.1 of the bundled Inter and IBM
Plex Mono (`assets/*-LICENSE.txt`). Icebreak's `Cargo.toml` patches it in over the
git dependency, `[patch."https://github.com/anomalyco/rune"]`, so every Rune
crate still builds from the git source and only this one comes from here.

Rune maps a system font file into memory only when the file is under
`/usr/share/fonts` or `/usr/local/share/fonts`, and reads any other whole into
the heap. NixOS keeps its fonts in `/nix/store`, so the 22 fallback font files
that the window's first screen loads (DejaVu, Noto Sans and Symbols, Noto Color
Emoji) were 22 MB of anonymous memory, 23 of the window's 36.8 MB at idle.
[The measurements](../../docs/measurements/README.md#the-rune-window-at-idle)
have the numbers.

Changes, marked `Icebreak:` in the source:

- `src/fonts/system_fonts/mmap.rs`: on Unix other than Apple and Android,
  `is_immutable_system_font_path` also accepts a canonical path inside
  `/nix/store`, so `load_file` maps a font there. Nix's files are root-owned,
  mode 0444 and never rewritten in place; garbage collection unlinks them, which
  leaves a mapping valid. The font directories NixOS and `nix profile` put on
  the font path are symlinks into the store, which `canonicalize` resolves.
  `nix_store_tests` tests it. The change as a patch for Rune, to offer upstream:
  `upstream.patch`.
- `src/fonts/width_cache.rs`: `WidthCache::insert` evicts roughly half of
  cached entries (`evict_half`) instead of wiping the entire cache at capacity.
- `src/fonts/system_fonts/fontconfig_ffi.rs`: `sort_generic_families` reads
  `FC_FAMILY[0]` directly from `FcFontSet` patterns and falls back to
  `FcFontRenderPrepare` only when absent.
- `Cargo.toml`: `workspace = true` keys written out from Rune's workspace as of
  that rev (the Rune crates as git dependencies on the same rev, `libc`,
  `wasm-bindgen`, the lints, the edition), because the crate is no longer in
  Rune's workspace.

Left out, because the build doesn't need them or they sit outside this crate:

- `assets/web/Inter-*.ttf`, the uncut web faces that only a test compares with.
  `assets/web/first/` and the raw `assets/Inter-*.ttf` stay: tests build with
  them.
- JavaScript tests (`*.test.mjs`).
- The tests that embed fonts from other Rune crates (`rune/assets`, `site/`,
  `www/`) or read `scripts/web-fonts.sh`: `collection/tests.rs`,
  `default_fonts_tests.rs`, `system_fonts/blobs_tests.rs`,
  `system_fonts/installed_tests.rs`, `system_fonts/android/tests.rs`,
  `woff2/tests.rs`, the `woff2` module's disabled-feature test and
  `embedded_inter_first_ranges_match_web_fonts_script`. The test of the mapping
  threshold and of temp paths staying out of the mapping, which was in
  `collection/tests.rs`, is copied into `mmap.rs` as `tests`.

To move to a newer Rune rev: copy `crates/rune-text-fonts` from it again, prune
the same files, apply `upstream.patch` (or drop it, if Rune has merged it), and
change `rev` in `Cargo.toml` to match the rev the workspace uses.
Run `cargo test -p rune-text-fonts`.
