//! State the window keeps between frames for `keybinds`, `keybinds/record`.

use icebreak_protocol::keybinds::Action;
use icebreak_protocol::keybinds::Recorder;
use icebreak_protocol::keybinds::Status;
use icebreak_protocol::keybinds::TALK_SHORTCUT;
use icebreak_protocol::keybinds::Watched;

/// The watcher, what it watches and what it said of where they work, and
/// how many watches there have been, so a word from an old one is let go.
#[derive(Default)]
pub struct Keybinds {
    pub watcher: Option<Box<dyn std::any::Any>>,
    pub watched: Vec<Watched>,
    pub status: Option<Status>,
    pub count: u64,
    /// A keybind's keys being recorded in Settings.
    pub recording: Option<Recording>,
}

impl Keybinds {
    /// What Voice says under push to talk's key, while it's watched.
    pub fn talk_note(&self) -> String {
        self.status
            .as_ref()
            .filter(|_| {
                self.watched
                    .iter()
                    .any(|watched| watched.id == TALK_SHORTCUT)
            })
            .map(Status::talk_note)
            .unwrap_or_default()
    }
}

/// Which keys are recorded: push to talk's, or a keybind's by its id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Talk,
    Binding(u32),
}

/// A recording under way.
pub struct Recording {
    pub target: Target,
    pub recorder: Recorder,
}

impl Recording {
    /// The keys so far, as Settings shows them.
    pub fn shown(&self) -> String {
        self.recorder.shown()
    }
}

/// What the watcher tells, from its own threads.
#[derive(Clone, Debug)]
pub enum Told {
    /// Where the keybinds work, and what the desktop gave each.
    Status(Status),
    /// A toggling keybind was pressed.
    Toggled(Action),
}
