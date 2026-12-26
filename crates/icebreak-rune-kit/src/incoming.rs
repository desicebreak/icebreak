//! What another app shared into Icebreak, from a phone's share sheet: it
//! waits, copied, for the person to choose a conversation
//! (`icebreak-rune-composer`'s `share_to`), then goes into that composer,
//! not sent. All of it comes from outside: the text is cut to a length and
//! the files to a number and a size, their names lose any path, and nothing
//! is sent or run.

use std::path::PathBuf;

use icebreak_app_state::Action;
use icebreak_model::chat::MAX_FILES;
use icebreak_text::i18n::tr;
use rune::{SharedContent, TextEdit, Tx};

use crate::{pump::Inbound, uploads::Place, window::Window};

/// The most characters of shared text kept.
pub const TEXT_LIMIT: usize = 8_000;
/// The most bytes the files of one share may hold together: the largest
/// upload Discord takes.
pub const BYTES_LIMIT: u64 = 500 * 1024 * 1024;

#[derive(Default)]
pub struct Incoming {
    pub waiting: Option<Waiting>,
    /// What the destinations are searched with.
    pub search: TextEdit,
    /// Which share the copies being made are for.
    count: u64,
}

pub struct Waiting {
    seq: u64,
    pub text: String,
    /// The copies; none while they're being made.
    pub files: Option<Vec<PathBuf>>,
    /// How many files were shared and are being copied.
    pub file_count: usize,
    /// Some of it was too long, too big, too many or unreadable.
    pub cut: bool,
    /// The conversation chosen, until its composer takes it.
    pub chosen: Option<String>,
}

/// `text` without control characters but line breaks and tabs, cut to
/// [`TEXT_LIMIT`]; true when it was cut.
fn clean_text(text: &str) -> (String, bool) {
    let text = text.replace("\r\n", "\n");
    let mut kept = text
        .chars()
        .filter(|c| matches!(c, '\n' | '\t') || !c.is_control());
    let cleaned: String = kept.by_ref().take(TEXT_LIMIT).collect();
    let cut = kept.next().is_some();
    (cleaned.trim().to_owned(), cut)
}

impl Window {
    /// Another app shared `content` with Icebreak.
    pub fn shared_in(&mut self, content: SharedContent, _: &mut Tx) {
        self.receive_share(content);
        self.around.hand_over(None, true);
    }

    /// Keeps what was shared until the person chooses where it goes. A later
    /// share replaces one still waiting.
    pub fn receive_share(&mut self, content: SharedContent) {
        let text = content.text.or(content.subject).unwrap_or_default();
        let (text, mut cut) = clean_text(&text);
        let mut files = content.files;
        if files.len() > MAX_FILES {
            files.truncate(MAX_FILES);
            cut = true;
        }
        if text.is_empty() && files.is_empty() {
            tracing::warn!("another app shared nothing Icebreak can take");
            return;
        }
        let file_count = files.len();
        let seq = self.begin_waiting(text, files.is_empty().then(Vec::new), file_count, cut);
        if files.is_empty() {
            return;
        }
        let Some(send) = self.pump.sender() else {
            return;
        };
        let staging = self.dialogs.staging.clone();
        // Off the window's thread: a copy streams a whole file.
        self.client.runtime().handle().spawn_blocking(move || {
            let mut left = BYTES_LIMIT;
            let mut cut = false;
            let mut copies = Vec::with_capacity(files.len());
            for handle in &files {
                match staging.copy_within(handle, left) {
                    Ok((path, bytes)) => {
                        left -= bytes;
                        copies.push(path);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "left out a shared file");
                        cut = true;
                    }
                }
            }
            send(Inbound::Shared(seq, copies, cut));
        });
    }

    /// Files of Icebreak's own that need a conversation chosen for them.
    pub(crate) fn keep_for_later(&mut self, files: Vec<PathBuf>) {
        let count = files.len();
        self.begin_waiting(String::new(), Some(files), count, false);
    }

    fn begin_waiting(
        &mut self,
        text: String,
        files: Option<Vec<PathBuf>>,
        file_count: usize,
        cut: bool,
    ) -> u64 {
        self.incoming.count += 1;
        let seq = self.incoming.count;
        self.incoming.search = TextEdit::new("");
        self.incoming.waiting = Some(Waiting {
            seq,
            text,
            files,
            file_count,
            cut,
            chosen: None,
        });
        seq
    }

    /// The copies of share `seq` are made.
    pub fn shared_copied(&mut self, seq: u64, files: Vec<PathBuf>, cut: bool) {
        let Some(waiting) = &mut self.incoming.waiting else {
            return;
        };
        if waiting.seq != seq {
            return;
        }
        waiting.cut |= cut;
        waiting.file_count = files.len();
        if files.is_empty() && waiting.text.is_empty() {
            self.incoming.waiting = None;
            self.client
                .app
                .state
                .show_news(tr("Some of what was shared was left out."));
            return;
        }
        waiting.files = Some(files);
    }

    /// Whether the page that asks where a share goes shows.
    pub fn choosing_a_destination(&self) -> bool {
        self.incoming
            .waiting
            .as_ref()
            .is_some_and(|waiting| waiting.chosen.is_none())
    }

    /// The person chose `room`: it opens, and takes what was shared once it
    /// can.
    pub fn share_into(&mut self, room: String) {
        let Some(waiting) = &mut self.incoming.waiting else {
            return;
        };
        waiting.chosen = Some(room.clone());
        self.settings.open = false;
        self.dispatch(Action::Open(room));
    }

    /// Drops what was shared; true when something was waiting to be placed.
    pub fn cancel_share(&mut self) -> bool {
        let choosing = self.choosing_a_destination();
        if choosing {
            self.incoming.waiting = None;
        }
        choosing
    }

    /// Puts what was shared into the chosen conversation's composer, once its
    /// copies are made and it can be written in.
    pub(crate) fn place_shared(&mut self) {
        let Some(waiting) = &mut self.incoming.waiting else {
            return;
        };
        let Some(room) = waiting.chosen.as_ref() else {
            return;
        };
        let state = self.client.state();
        // The person went elsewhere: ask again rather than follow them.
        if state.selected.as_ref() != Some(room) {
            waiting.chosen = None;
            return;
        }
        if waiting.files.is_none() || !state.can_write() {
            return;
        }
        let Some(Waiting {
            text, files, cut, ..
        }) = self.incoming.waiting.take()
        else {
            return;
        };
        let files = files.unwrap_or_default();
        if !files.is_empty() {
            self.stage_dropped(Place::Channel, &files);
        }
        if !text.is_empty() {
            let draft = self.client.state().draft();
            let draft = if draft.trim().is_empty() {
                text
            } else {
                format!("{draft}\n{text}")
            };
            self.dispatch(Action::SetDraft(draft));
        }
        if cut {
            self.client
                .app
                .state
                .show_news(tr("Some of what was shared was left out."));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_text_is_cleaned_and_cut() {
        assert_eq!(
            clean_text("  a\r\nb\u{0}\u{7}\tc  "),
            ("a\nb\tc".to_owned(), false)
        );
        let (kept, cut) = clean_text(&"é".repeat(TEXT_LIMIT + 1));
        assert!(cut);
        assert_eq!(kept.chars().count(), TEXT_LIMIT);
    }
}
