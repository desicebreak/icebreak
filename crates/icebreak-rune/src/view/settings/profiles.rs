//! Profiles: the editor of this account's profile, main or per server.

use rune::El;

use crate::window::Window;

pub(super) fn page(w: &Window) -> El {
    crate::view::profile_editor::page(w)
}
