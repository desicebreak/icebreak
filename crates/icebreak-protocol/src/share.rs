//! What a phone shares out through the system, for [`crate::desktop::Desktop`].

use std::path::PathBuf;

/// The system's share sheet, as a platform has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShareSheet {
    /// None: the desktop, where Share isn't offered.
    #[default]
    Absent,
    /// Rune shows it (iOS).
    Window,
    /// The desktop shows it itself, through [`crate::desktop::Desktop::share`]
    /// (Android, whose share sheet Rune doesn't show).
    Own,
}

/// What goes to the share sheet: a text or link, or files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sharing {
    pub text: Option<String>,
    pub files: Vec<PathBuf>,
}
