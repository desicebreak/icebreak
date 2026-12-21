//! What the kit's code asks of the areas above it: the few things it calls
//! that only a higher area can do. A lower area can't import a higher one
//! (the areas form a DAG, `docs/client/structure.md`), so the higher area
//! hands its function in here, and `icebreak-rune` installs them all
//! once, in `app_spec`, before any window is made.

use std::sync::OnceLock;

use icebreak_audio::sounds::Sound;
use rune::{KeyEvent, Tx};

use crate::{ui::settings::Section, window::Window};

/// What the areas above do for those below.
pub struct Hooks {
    /// Escape: closes the topmost layer, true when one closed
    /// (`window/keys.rs`).
    pub escape: fn(&mut Window) -> bool,
    /// Opens Settings (the Settings area), for the call popups, the friends
    /// screen, the account menu, a menu and the plugins.
    pub open_settings: fn(&mut Window),
    /// The same, open on a section.
    pub open_settings_on: fn(&mut Window, Section),
    /// One of Icebreak's sounds at a share of its loudness (the desktop
    /// around the window), for Settings → Sounds' previews.
    pub play: fn(&Window, Sound, f32),
    /// The composer's Alt+Up: steps into the messages (the timeline), true
    /// when the key was one.
    pub composer_steps_in: fn(&mut Window, &KeyEvent, &mut Tx) -> bool,
}

static HOOKS: OnceLock<Hooks> = OnceLock::new();

/// Sets the hooks; a second call (another window in the same process, as the
/// tests make) keeps the first.
pub fn install(hooks: Hooks) {
    let _ = HOOKS.set(hooks);
}

impl Window {
    /// Escape, as the window's keys take it.
    pub fn escape(&mut self) -> bool {
        HOOKS.get().is_some_and(|hooks| (hooks.escape)(self))
    }

    /// Settings, as the avatar menu or a shortcut opens it.
    pub fn open_settings(&mut self) {
        if let Some(hooks) = HOOKS.get() {
            (hooks.open_settings)(self);
        }
    }

    /// Settings, open on `section`, as a notification of a release opens
    /// About.
    pub fn open_settings_on(&mut self, section: Section) {
        if let Some(hooks) = HOOKS.get() {
            (hooks.open_settings_on)(self, section);
        }
    }

    /// One of Icebreak's sounds at `share` of its loudness, as Settings →
    /// Sounds has it; none while deafened in a call, but deafening's own,
    /// or while streamer mode silences sounds.
    pub fn play(&self, sound: Sound, share: f32) {
        if let Some(hooks) = HOOKS.get() {
            (hooks.play)(self, sound, share);
        }
    }

    /// The composer's Alt+Up: the newest message is the one stepped on.
    pub fn composer_steps_in(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        HOOKS
            .get()
            .is_some_and(|hooks| (hooks.composer_steps_in)(self, event, tx))
    }
}
