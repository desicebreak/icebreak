//! What just happened, in a line for the person: news under the header, or
//! an error in a dialog.

use super::{AppState, STOPPED};

/// A line for the person, until they dismiss it or another takes its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusNotice {
    pub text: String,
    /// Something failed or was refused, which a dialog says; the rest is a
    /// banner's.
    pub error: bool,
    /// It goes on, as the connection having stopped does, so a banner still
    /// says it once its dialog is closed.
    pub lasts: bool,
    /// The person closed its dialog.
    pub seen: bool,
}

impl StatusNotice {
    pub fn error(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            error: true,
            lasts: false,
            seen: false,
        }
    }

    pub fn news(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            error: false,
            lasts: false,
            seen: false,
        }
    }
}

impl std::ops::Deref for StatusNotice {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

impl AppState {
    /// Tells the person that something failed or was refused.
    pub fn show_error(&mut self, text: impl Into<String>) {
        self.notice = Some(StatusNotice::error(text));
    }

    /// Tells the person that the connection stopped: once, as each command
    /// sent after fails with it. The preview never had one.
    pub fn show_stopped(&mut self) {
        let told = (self.notice.as_ref()).is_some_and(|notice| notice.lasts);
        if !self.preview && !told {
            self.notice = Some(StatusNotice {
                lasts: true,
                ..StatusNotice::error(STOPPED)
            });
        }
    }

    /// Closes the notice, or only its dialog where a banner goes on saying
    /// it.
    pub fn dismiss_notice(&mut self) {
        match &mut self.notice {
            Some(notice) if notice.lasts && !notice.seen => notice.seen = true,
            _ => self.notice = None,
        }
    }

    /// Tells the person what was done or goes on.
    pub fn show_news(&mut self, text: impl Into<String>) {
        self.notice = Some(StatusNotice::news(text));
    }
}
