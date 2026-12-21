//! A channel's threads and a forum's settings and read marks.

use crate::chat::{ForumInfo, ListedThread, ReadMarks};

/// What an account knows of its servers' threads and forums. `room` is a
/// channel's or thread's room id.
pub trait Threads {
    /// The threads of a channel this account knows of and may see.
    fn known_threads(&self, room: &str) -> Vec<ListedThread> {
        let _ = room;
        vec![]
    }

    /// What a forum says of its posts.
    fn forum_info(&self, room: &str) -> Option<ForumInfo> {
        let _ = room;
        None
    }

    /// What this account has read of a channel or thread.
    fn read_marks(&self, room: &str) -> Option<ReadMarks> {
        let _ = room;
        None
    }
}
