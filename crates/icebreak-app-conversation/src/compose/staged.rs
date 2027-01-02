//! The name and alt text written on a file before it's sent.

use super::*;
use icebreak_app_state::action::{StagedEdit, StagedIn};
use icebreak_model::chat::MAX_DESCRIPTION;

/// The most characters a file's name may have, as Discord limits it.
const MAX_NAME: usize = 1024;

#[doc(hidden)]
pub trait ComposeStagedActions {
    /// Writes on the file at `index` of a next message: its name anywhere,
    /// its alt text where the room's network keeps one.
    fn edit_staged(&mut self, within: StagedIn, index: usize, edit: StagedEdit) -> Vec<Effect>;
}

impl ComposeStagedActions for Application {
    fn edit_staged(&mut self, within: StagedIn, index: usize, edit: StagedEdit) -> Vec<Effect> {
        let state = &mut self.state;
        // The networks with spoilers are those that keep alt text: Discord.
        let describes = match within {
            StagedIn::Channel => state.can_mark_spoilers(),
            StagedIn::Aside => state.aside_can_mark_spoilers(),
            StagedIn::First => state.can_mark_first_spoilers(),
        };
        let files = match within {
            StagedIn::Channel => state
                .selected
                .as_ref()
                .and_then(|room| state.staged.get_mut(room)),
            StagedIn::Aside => state
                .aside
                .as_ref()
                .and_then(|aside| state.staged.get_mut(&aside.room)),
            StagedIn::First => state
                .new_thread
                .as_mut()
                .filter(|form| !form.starting)
                .map(|form| &mut form.files),
        };
        if let Some(file) = files.and_then(|files| files.get_mut(index)) {
            match edit {
                StagedEdit::Name(name) => {
                    file.name = name.chars().take(MAX_NAME).collect();
                }
                StagedEdit::Description(words) if describes => {
                    file.description = words.chars().take(MAX_DESCRIPTION).collect();
                }
                StagedEdit::Description(_) => {}
            }
        }
        vec![]
    }
}
