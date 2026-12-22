//! Reading messages aloud.

/// What the window asks of speech, as [`Action::Speech`](super::Action).
pub enum SpeechAction {
    /// Reads the message `item` aloud, in place of whatever is being read.
    Speak(String),
    Stop,
}
