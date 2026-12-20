//! State the window keeps between frames for `view/mfa`.

use icebreak_protocol::chat::MfaMethod;
use rune::TextEdit;

/// Window-local code input for the active MFA prompt.
pub struct MfaUi {
    pub code: TextEdit,
    pub told_code: String,
    pub prompt_id: Option<u64>,
    pub method: Option<MfaMethod>,
}

impl Default for MfaUi {
    fn default() -> Self {
        Self {
            code: TextEdit::new(""),
            told_code: String::new(),
            prompt_id: None,
            method: None,
        }
    }
}
