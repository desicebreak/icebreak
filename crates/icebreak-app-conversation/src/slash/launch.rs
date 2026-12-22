//! Writing a command chosen in the apps launcher, and keeping the message
//! the composer held when it was, so choosing a command loses nothing.

use super::*;

#[doc(hidden)]
pub trait LaunchActions {
    /// [`OverlayAction::WriteCommand`]: the composer writes this command of
    /// the open room, as picking it after `/` does. A message the composer
    /// held is kept until the command is sent or closed. A command already
    /// being written stays when it's the one chosen; another takes its
    /// place.
    fn write_chosen_command(&mut self, command: &str, path: &[String]) -> Vec<Effect>;
    /// The draft `room`'s composer takes for `body`: the message kept for it
    /// when it was emptied after Backspace put a command's name back.
    fn kept_draft_back(&mut self, room: &str, body: String) -> String;
}

impl LaunchActions for Application {
    fn write_chosen_command(&mut self, command: &str, path: &[String]) -> Vec<Effect> {
        let Some(room) = self.state.selected.clone() else {
            return vec![];
        };
        let writing = self.state.command_draft();
        let same = writing.is_some_and(|draft| {
            text(&draft.command, "id") == command && draft.path.as_slice() == path
        });
        if same || self.state.preview {
            return vec![];
        }
        let replacing = writing.is_some();
        let Some(picked) = self
            .slash_commands(&room, "")
            .into_iter()
            .find(|offered| offered.command == command && offered.path == path)
        else {
            return vec![];
        };
        // With a command being written, or a name searched for after `/`,
        // the composer's text is theirs, not a message.
        if !replacing && self.state.slash_query().is_none() {
            let held = self.state.draft_in(&room);
            if !held.trim().is_empty() {
                let held = held.to_owned();
                self.state.slash.kept.insert(room.clone(), held);
            }
        }
        self.write_command(room, picked)
    }

    fn kept_draft_back(&mut self, room: &str, body: String) -> String {
        if self.state.command_draft().is_some() || body.starts_with('/') {
            return body;
        }
        // Anything else typed over it is a message of its own.
        match self.state.slash.kept.remove(room) {
            Some(kept) if body.is_empty() => kept,
            _ => body,
        }
    }
}
