//! State the window keeps between frames for `view/person_dialog`.

use icebreak_core::application::PersonAsk;
use rune::TextEdit;

/// The dialog's field, and which dialog it was made for, so another
/// dialog starts from the core's text.
#[derive(Default)]
pub struct PersonText {
    pub edit: TextEdit,
    /// Don't ask again, ticked in a call's question.
    pub skip_ask: bool,
    pub made_for: Option<(String, PersonAsk, bool)>,
}
