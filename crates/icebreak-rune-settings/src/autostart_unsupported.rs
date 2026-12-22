//! No starting at sign-in on Android and iOS, where apps don't start
//! themselves: Settings reads none, and hides the choice. `autostart.rs` is
//! the desktop's.

use icebreak_protocol::desktop::Autostart;

use icebreak_rune_kit::window::Window;

/// What Settings asks of starting at sign-in, as `autostart.rs` answers it on
/// the desktop.
pub trait WindowAutostart {
    fn read_autostart(&mut self) -> Option<Autostart>;
    fn change_autostart(&mut self, mode: Autostart);
    fn refresh_autostart(&mut self);
}

impl WindowAutostart for Window {
    fn read_autostart(&mut self) -> Option<Autostart> {
        None
    }

    fn change_autostart(&mut self, _mode: Autostart) {}

    fn refresh_autostart(&mut self) {}
}
