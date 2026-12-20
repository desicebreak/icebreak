//! Posting in a Discord forum, as the form at the top of Discord's forum
//! (the behaviour is in the conversation area; this file holds the types)

use super::*;
use crate::chat::ForumTag;

/// The longest title a post may have, in characters, as Discord's client
/// allows.
pub const POST_TITLE_LIMIT: usize = 100;
/// The most tags a post may have.
pub const POST_TAGS: usize = 5;

/// The form for a post in a forum.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewPost {
    /// The forum's room id.
    pub room: String,
    pub title: String,
    pub body: String,
    /// The tags chosen, by id, in the order they were.
    pub tags: Vec<String>,
    pub posting: bool,
    pub error: Option<String>,
    /// Closing it asks first, as something was written.
    pub leaving: bool,
    /// The files that went with the post, which leave the form once made.
    pub sent: Vec<PathBuf>,
}

impl AppState {
    /// The form for a post in the forum on screen, while it's open.
    pub fn new_post(&self) -> Option<&NewPost> {
        let forum = self.forum()?;
        self.new_post
            .as_ref()
            .filter(|post| post.room == forum.list.room)
    }
}
