//! Voice & calls views the window's layout calls: the sidebar dock, the
//! voice channel's stage and the switch-voice question; they live in
//! `call/`.

use icebreak_model::chat::ChatRoom;
use rune::El;

use icebreak_rune_kit::window::Window;

/// Sidebar dock rendered above the account bar while connected to a call or
/// when a voice error is present (`call::dock`).
pub fn dock(w: &Window) -> Option<El> {
    super::call::dock::view(w)
}

/// Main-area voice channel stage (tiles + call controls).
pub fn stage(w: &Window, room: &ChatRoom) -> El {
    super::call::stage_view::view(w, room)
}

/// Modal asking for confirmation when switching from an active call to another.
pub fn switch_modal(w: &Window, target_id: &str) -> El {
    super::call::dm::switch_modal(w, target_id)
}
