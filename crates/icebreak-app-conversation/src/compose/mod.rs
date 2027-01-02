//! The composer: drafts, replies and edits, mentions, files and sending.

use crate::prelude::*;
use crate::*;
use icebreak_model::chat::{MAX_FILES, Staged};

mod answers;
mod drafts;
mod sending;
mod staged;

pub use answers::ComposeAnswerActions;
pub use drafts::ComposeActions;
pub use sending::ComposeSendActions;
pub use staged::ComposeStagedActions;
/// What the window asks of this area.
pub trait ComposeQueries {
    /// Whether a voice message can be recorded in the open conversation, as
    /// Discord's client shows its button: a Discord DM, or a channel that
    /// isn't a forum where this account may write and send voice messages.
    fn can_record_voice_messages(&self) -> bool;
}

trait ComposeHelpers {
    /// Adds files to a room's next message, up to as many and as large as
    /// it takes, saying why any can't go.
    fn stage_in(&mut self, id: String, paths: Vec<PathBuf>);
}

impl ComposeQueries for Application {
    fn can_record_voice_messages(&self) -> bool {
        !self.state.preview
            && self.state.conversation_that(|_| true).is_some_and(|room| {
                room.capabilities.contains(Capability::VoiceMessages)
                    && self.state.discord().online
                    && self.state.forum().is_none()
                    && self.state.can_write_in(&room.id)
                    && (room.direct
                        || self.may(
                            &room.id,
                            icebreak_model::chat::Permission::SendVoiceMessages,
                        ))
            })
    }
}

impl ComposeHelpers for Application {
    fn stage_in(&mut self, id: String, paths: Vec<PathBuf>) {
        let Some(limit) = self
            .state
            .rooms
            .iter()
            .find(|room| room.id == id)
            .map(|room| room.upload_limit)
        else {
            return;
        };
        // [`stage_files`] can't ask about a file, its answer living on the
        // application, so this room's files go in the same way here, a plugin
        // seeing each one first.
        let mut files = Vec::new();
        let mut problem = None;
        let mut taken = self.state.staged.get(&id).map_or(0, Vec::len);
        for path in paths {
            if taken >= MAX_FILES {
                problem = problem.or(Some(too_many_files()));
                break;
            }
            match Staged::read(path, limit) {
                Ok(file) => {
                    taken += 1;
                    // `attachment.pre_upload` sees the file before the composer
                    // takes it: a plugin may rename it or withhold it, and the
                    // answer stages it, so nothing here waits on a plugin.
                    #[cfg(feature = "plugins")]
                    if self.tap_plugins_upload(&id, &file) {
                        continue;
                    }
                    files.push(file);
                }
                Err(error) => problem = problem.or(Some(error)),
            }
        }
        let staged = self.state.staged.entry(id).or_default();
        staged.extend(files);
        self.state.notice = problem.map(StatusNotice::error);
    }
}

/// Preview messages render as Markdown when they contain its punctuation.
pub fn has_markdown(body: &str) -> bool {
    body.contains(['*', '_', '`', '~', '['])
}

/// Why a message can't take another file.
pub(crate) fn too_many_files() -> String {
    format!("A message carries up to {} files.", MAX_FILES)
}

/// Adds files to a message's, up to as many and as large as it takes:
/// why any couldn't go, if any couldn't.
pub(crate) fn stage_files(
    staged: &mut Vec<Staged>,
    paths: Vec<PathBuf>,
    limit: u64,
) -> Option<String> {
    let mut problem = None;
    for path in paths {
        if staged.len() >= MAX_FILES {
            problem = Some(too_many_files());
            break;
        }
        match Staged::read(path, limit) {
            Ok(file) => staged.push(file),
            Err(error) => problem = problem.or(Some(error)),
        }
    }
    problem
}

/// A person an edited Discord message mentioned, as a candidate the edit's
/// text can name again: `@Name` goes back as `<@id>`.
fn kept_mention(mentioned: &mention::Mentioned) -> Option<Candidate> {
    let mention::Target::User(id) = &mentioned.target else {
        return None;
    };
    let name = mentioned.text.strip_prefix('@')?;
    if name.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(Candidate {
        name: name.to_owned(),
        username: None,
        mention: format!("<@{id}>"),
        avatar: None,
        color: None,
        group: false,
        channel: false,
        voice: false,
    })
}

/// `kept` without the names two different people share (ignoring case),
/// such as two unknown people both shown as `@Discord user`: which of them
/// the text means can't be told, so such a name stays plain text rather than
/// mentioning the wrong one.
fn unambiguous(kept: Vec<Candidate>) -> Vec<Candidate> {
    let shared = |candidate: &Candidate| {
        kept.iter().any(|other| {
            other.mention != candidate.mention && other.name.eq_ignore_ascii_case(&candidate.name)
        })
    };
    let keep: Vec<bool> = kept.iter().map(|candidate| !shared(candidate)).collect();
    kept.into_iter()
        .zip(keep)
        .filter_map(|(candidate, keep)| keep.then_some(candidate))
        .collect()
}
