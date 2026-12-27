//! What the window gives back while memory is short: the decoded pictures
//! nothing shows and the spare previews. See docs/memory.md.

use icebreak_app_state::Action;
use icebreak_memory::{Given, Source};
use icebreak_rune_kit::pictures::let_go_of_unpacked;
use rune::{App, AppHandle};

use crate::window::Window;

/// Starts listening to the system, and gives `app`'s window back what it can
/// each time memory turns short. The warnings Rune receives count too: they
/// are all Android, iOS and macOS send.
pub(crate) fn listen(app: App<Window>) -> App<Window> {
    let window: AppHandle<Window> = app.handle();
    icebreak_memory::on_short(move || window.update(|w, _| w.give_memory_back()));
    let window: AppHandle<Window> = app.handle();
    icebreak_memory::on_enough(move || window.update(|w, _| w.dispatch(Action::HoldPictures)));
    let window: AppHandle<Window> = app.handle();
    icebreak_memory::on_quiet(move || window.update(|_, _| let_go_of_unpacked()));
    icebreak_memory::watch();
    app.on_memory_warning(|_, _| {
        icebreak_memory::warn(Source::System);
        false
    })
}

pub(crate) trait WindowMemory {
    fn give_memory_back(&mut self);
    /// Lets go of the decoded pictures nothing shows.
    fn let_go_of_pictures(&mut self);
    /// Says whether someone would notice the window or a call waiting.
    fn tell_in_use(&self);
}

impl WindowMemory for Window {
    fn give_memory_back(&mut self) {
        self.let_go_of_pictures();
        self.dispatch(Action::ReleasePreviews);
    }

    fn let_go_of_pictures(&mut self) {
        let held = self.held_pictures();
        let (count, bytes) = decoded(self);
        ask_again(self);
        self.dispatch(Action::TrimPictures(held));
        let_go_of_unpacked();
        let (left, left_bytes) = decoded(self);
        icebreak_memory::gave(Given {
            pictures: count.saturating_sub(left),
            picture_bytes: bytes.saturating_sub(left_bytes),
            ..Given::default()
        });
    }

    fn tell_in_use(&self) {
        let watched = self.around.focused && !self.away.inactive;
        icebreak_memory::in_use(watched || self.client.state().voice.active());
    }
}

/// Most rows ask for their pictures each time they show. These views ask
/// once, when what they list changes: they forget that they did, so that a
/// row scrolled back to isn't left without its picture.
fn ask_again(window: &mut Window) {
    window.forum_ui.pictures_for = usize::MAX;
    window.profile_pictures = std::sync::Weak::new();
    window.own_pictures = std::sync::Weak::new();
    window.areas.server_admin.peek.made_for = None;
    window.areas.profile.editor.asked = (0, false);
}

/// How many decoded pictures the state holds, and the bytes they take, packed
/// or not.
fn decoded(window: &Window) -> (u64, u64) {
    let state = window.client.state();
    let gifs = state
        .gifs
        .pictures
        .values()
        .filter_map(|asked| asked.decoded());
    let pictures = state.pictures.values().chain(gifs);
    pictures.fold((0, 0), |(count, bytes), picture| {
        (count + 1, bytes + picture.rgba.held() as u64)
    })
}
