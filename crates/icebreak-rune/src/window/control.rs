//! Runs a line of the test control file (`ICEBREAK_UI_TEST_CONTROL`,
//! `icebreak_rune_kit::control_file`) on the window.

use crate::desktop::WindowDesktop;
use rune::Tx;

use crate::window::Window;
use icebreak_rune_kit::{
    control_file::{Command, allocator_stats, parse, trim},
    look::Look,
};

pub(crate) trait WindowControl {
    fn run_control(&mut self, command: &str, tx: &mut Tx);
}

impl WindowControl for Window {
    fn run_control(&mut self, command: &str, tx: &mut Tx) {
        tracing::info!(command, "test window control");
        match parse(command) {
            Command::Stats => allocator_stats(),
            Command::Trim => trim(),
            Command::Quit => {
                self.around.quit();
                tx.quit();
            }
            Command::Close | Command::Destroy => {
                let _ = self.on_close_request(tx);
                self.around.close_window();
            }
            Command::Open | Command::Show => self.around.open_window(),
            Command::Hide => self.around.close_window(),
            Command::Act(action) => self.dispatch(action),
            Command::Theme(id) => {
                let (resolved, look) = Look::from_id(Some(&id));
                if resolved == id {
                    self.prefs.set_theme(resolved);
                    self.look = look;
                } else {
                    tracing::warn!(id, "no such theme");
                }
            }
            Command::Unknown => tracing::warn!(command, "unknown window control"),
        }
    }
}
