//! Profiles: the editor of this account's profile, main or per server.

use rune::El;

use icebreak_rune_kit::window::Window;

pub(super) use icebreak_rune_people::profile_editor::PREVIEW;

pub(super) fn page(w: &Window) -> El {
    icebreak_rune_people::profile_editor::page(w)
}
