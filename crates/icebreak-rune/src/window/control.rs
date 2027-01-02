//! Runs a line of the test control file (`ICEBREAK_UI_TEST_CONTROL`,
//! `icebreak_rune_kit::control_file`) on the window.

use crate::{desktop::WindowDesktop, memory::WindowMemory};
use icebreak_app_state::Action;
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
            Command::Memory(what) => match what.as_str() {
                "short" => icebreak_memory::warn(icebreak_memory::Source::Test),
                "pictures" => self.let_go_of_pictures(),
                "rest" => icebreak_memory::give_back(),
                "previews" => self.dispatch(Action::ReleasePreviews),
                "status" => {
                    let status = icebreak_memory::status();
                    let pictures = &self.client.state().pictures;
                    let bytes: usize = pictures.values().map(|p| p.rgba.held()).sum();
                    tracing::info!(?status, pictures = pictures.len(), bytes, "memory");
                }
                _ => tracing::warn!(command, "unknown window control"),
            },
            Command::Theme(id) => {
                let (resolved, look) = Look::from_id(Some(&id));
                if resolved == id {
                    self.prefs.set_theme(resolved);
                    self.look = look;
                } else {
                    tracing::warn!(id, "no such theme");
                }
            }
            Command::Gifs(what) => {
                let ran = icebreak_rune_composer::picker::meter::control(self, &what, tx);
                if let Err(error) = ran {
                    tracing::warn!(%error, what, "could not run the window control");
                }
            }
            Command::Unknown => tracing::warn!(command, "unknown window control"),
        }
    }
}
