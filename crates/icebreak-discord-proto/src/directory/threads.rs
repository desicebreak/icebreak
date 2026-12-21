//! A channel's threads and a forum's settings and read marks, read from the
//! snapshot's servers.

use icebreak_model::{
    chat::{ForumInfo, ListedThread, ReadMarks},
    directory::Threads,
};

use crate::{
    ready::Access,
    snapshot::Snapshot,
    threads::{forum_tags, listed_thread, shown_emoji},
};

impl Threads for Snapshot {
    fn known_threads(&self, room: &str) -> Vec<ListedThread> {
        let Some((server, Some(channel), _)) = self.place(room) else {
            return vec![];
        };
        let names = self.names.read();
        server
            .threads()
            .filter(|thread| {
                thread.parent.as_deref() == Some(channel) && thread.marks.access != Access::Hidden
            })
            .filter_map(|thread| listed_thread(server, &names, thread.channel, thread.marks))
            .collect()
    }

    fn forum_info(&self, room: &str) -> Option<ForumInfo> {
        let (server, Some(channel), _) = self.place(room)? else {
            return None;
        };
        let channel = server.server.channel(channel)?;
        let forum = channel.forum.as_deref()?;
        Some(ForumInfo {
            tags: forum_tags(forum),
            by_creation: forum.by_creation,
            gallery: forum.gallery || channel.media,
            media: channel.media,
            match_all: forum.match_all,
            require_tag: forum.require_tag,
            reaction: forum.reaction.as_ref().map(shown_emoji),
        })
    }

    fn read_marks(&self, room: &str) -> Option<ReadMarks> {
        let (server, Some(channel), _) = self.place(room)? else {
            return None;
        };
        let marks = server.channel(channel)?.marks;
        Some(ReadMarks {
            opened: marks.opened,
            unread: marks.unread,
            last_read: marks.last_read,
        })
    }
}
