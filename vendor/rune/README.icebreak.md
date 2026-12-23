# Icebreak's keyboard changes in Rune's Android host

This is `crates/rune` of [Rune](https://github.com/anomalyco/rune) at rev
158edb00bcd15de5f28a074ae723ea326960504d, the one the window is pinned to, under
Rune's MIT licence (LICENSE). Icebreak's `Cargo.toml` patches it in over the git
dependency, `[patch."https://github.com/anomalyco/rune"]`, so every other Rune
crate still builds from the git source. `rune android build` takes the Kotlin
host from this folder too.

Android's on-screen keyboard could not send a message: its Return reached Rune
as an action, which a field with a word still in composition dropped, and no
field could ask for a Return that adds a line. A button pressed with a word
still composing read the text without it.

Changes, marked `Icebreak:` in the source:

- `src/platform/android/editor.rs`: a field's `enter_key_hint` picks the
  on-screen Return key (`EditorInfo.imeOptions`). `Enter` sets
  `IME_FLAG_NO_ENTER_ACTION`, so the keyboard commits a newline; the others set
  their action.
- `src/platform/android/input.rs`: a composition is committed before a key
  event or the keyboard's action key is routed. Rune drops Return while a
  composition is open, and typed keys would land in the middle of one.
- `src/platform/android/host/jni.rs`: a composition is committed as a touch or
  a mouse button goes down, so what a button reads holds the last word.
- `src/platform/android/ime_window.rs` and `page.rs`: finishing a composition
  leaves the cursor where it was, and a composing region that doesn't hold the
  cursor, or is asked for while keys are still on their way, is ignored.
  Hardware keys typed fast landed out of order: the keyboard marked a word it
  had heard of late, and Rune moved the cursor into it.
- `android/src/main/java/dev/rune/RuneView.kt`: a keyboard that sends Return as
  a key event (`FLAG_SOFT_KEYBOARD`) to such a field adds a line.

Android destroys the activity of an app swiped from the recent apps, and Rune
ended its Rust side with it, so a chat app lost its connections though a
foreground service kept the process.

- `android/src/main/java/dev/rune/RuneActivity.kt`: an activity whose
  `keepsHost` says so parks the runtime as it's destroyed, and the next
  activity takes it back.
- `android/src/main/java/dev/rune/RuneView.kt`: `detachForBackground` parks
  without the watchdog a configuration change has; `takeBackgroundHost`,
  `destroyBackgroundHost` and `pumpBackgroundHost` claim it, end it, and run
  what `AppHandle::update` queued for it.
- `src/platform/android/host/jni.rs`: `nativePumpParked`, as a parked runtime
  has no view for its waker to post to.

On Android a page whose runtime started after its activity had resumed never
learned it was focused, so the blur after it was dropped and `App::on_focus`
never said the app went behind another.

- `src/platform/android/page/entry/lifecycle.rs`: `set_host_focused_inner`
  keeps the focus of a page not started yet, and `ensure_runtime_inner` tells
  the runtime of it.

The source changes as a patch for Rune, to offer upstream: `upstream.patch`.

## What differs from the crate besides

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
left out above, write out its `workspace = true` keys, apply `upstream.patch`
(or drop the copy, if Rune has merged it), and change `rev` in `Cargo.toml` to
match the rev the workspace uses.
