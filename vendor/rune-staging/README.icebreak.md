# Icebreak's larger reuse of upload memory in Rune

This is `crates/rune-staging` of [Rune](https://github.com/anomalyco/rune) at rev
0d37cf922cfcb891d4fad74a70f79cd95b99cd72, the one the window is pinned to, under
Rune's MIT licence (LICENSE). Icebreak's `Cargo.toml` patches it in over the git
dependency, `[patch."https://github.com/anomalyco/rune"]`, so every other Rune
crate still builds from the git source.

Rune copies what a frame changed to the GPU through mapped chunks it reuses, 2 MiB
of them. A picker's grid of playing GIFs changes 2 to 8 MiB a frame, so most
pictures' upload made a buffer and freed it, which the driver takes
milliseconds over, on the window's thread.

Changes, marked `Icebreak:` in `src/lib.rs`:

- Up to 32 chunks and 32 MiB stay for the next frames while there's that much to
  upload. Rune's own rules let go of them: after 600 frames in a row of 512 KiB
  or less, and at rest.
- A frame that filled a chunk gets one twice as large, up to 2 MiB, so its
  uploads share a few instead of taking one each.
- `Cargo.toml`: `workspace = true` keys written out from Rune's workspace as of
  that rev, because the crate is no longer in it, and `unused_imports` allowed.

Cargo doesn't test a crate outside the workspace, so its unit tests don't run
here: run them in a Rune checkout.

The change as a patch for Rune, to offer upstream: `upstream.patch`.
