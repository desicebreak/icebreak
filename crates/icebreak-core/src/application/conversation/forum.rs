//! A Discord forum, which shows its posts in place of messages, as Discord's
//! client shows one: its active posts, pinned ones first, then its older,
//! archived ones a page at a time, or the posts a search of their titles
//! finds. Each post shows as a card with its first message. The active posts
//! are the server's, as its snapshot shares them; their first messages are
//! asked for ten at a time, for the cards near the top and then for more as
//! the list scrolls, as Discord's client asks for those it shows. Archived
//! pages and a search's results bring their own. All of it is kept only
//! while the forum shows.

use crate::application::conversation::prelude::*;
use crate::application::state::forum::{
    CARDS, ForumInfo, ForumPost, ForumPosts, ForumView, STARTERS_PER_ASK,
};
use crate::application::state::threads::ThreadList;
use crate::application::*;
use crate::chat::{ForumTag, ListedThread, PostStarter, PostStarters};
use std::collections::HashMap;

/// What the window asks of this area.
pub trait ForumQueries {
    /// The forum's posts as it shows them, while one shows.
    fn forum_posts(&self) -> Option<ForumPosts>;
    /// What the forum, by room id, says of its posts.
    fn forum_info(&self, room: &str) -> Option<ForumInfo>;
}

#[doc(hidden)]
pub trait ForumActions {
    /// Shows a forum, by room id, in place of messages: its posts, and the
    /// first messages of those on top. Discord sends its active posts, and
    /// any made while it shows, with the server's threads.
    fn show_forum(&mut self, room: String) -> Vec<Effect>;
    /// Picks a tag to filter the forum's posts by, or drops it, as its
    /// tags above the posts do.
    fn toggle_forum_tag(&mut self, tag: String) -> Vec<Effect>;
    /// Drops the tags the forum's posts are filtered by.
    fn clear_forum_tags(&mut self) -> Vec<Effect>;
    /// Sorts the forum on screen by when its posts were made, or by their
    /// latest message. Discord's client asks for the older ones the same
    /// way either way and sorts those it has.
    fn set_forum_sort(&mut self, by_creation: bool) -> Vec<Effect>;
    /// Switches between list view and gallery view for the open forum
    /// (media channels always stay in gallery view).
    fn set_forum_gallery(&mut self, gallery: bool);
    /// Forgets the forum, as another room shows.
    fn close_forum(&mut self) -> Vec<Effect>;
    /// Searches the posts' titles, as Enter in the forum's search does; an
    /// empty query shows the posts again.
    fn search_posts(&mut self, query: String) -> Vec<Effect>;
    /// Wants another page of cards, as the list does when scrolled near its
    /// end: their first messages, and older posts once the active ones run
    /// out.
    fn more_posts(&mut self) -> Vec<Effect>;
    /// Takes a page of posts for the forum, if it's the one it asked for,
    /// with their first messages.
    fn forum_page_came(
        &mut self,
        room: String,
        query: Option<String>,
        tags: &[String],
        offset: u32,
        result: Result<(Vec<ListedThread>, bool), String>,
        starters: PostStarters,
    ) -> Vec<Effect>;
    /// Takes first messages for the forum's cards, and asks for the next
    /// ones they want.
    fn posts_came(&mut self, room: String, result: Result<PostStarters, String>) -> Vec<Effect>;
    /// Asks for the first messages the cards on top want, unless some are
    /// on their way: the posts the server's snapshot knows, as archived
    /// pages and searches bring their own.
    fn ask_starters(&mut self) -> Vec<Effect>;
}

trait ForumHelpers {
    /// Changes the tags the forum on screen filters its posts by, and loads
    /// its older posts and the search that shows again with them.
    fn filter_forum(&mut self, change: impl FnOnce(&mut Vec<String>)) -> Vec<Effect>;
    /// The last message read in a forum, by room id, as a snowflake.
    fn forum_read(&self, room: &str) -> u64;
}

impl ForumQueries for Application {
    fn forum_posts(&self) -> Option<ForumPosts> {
        let forum = self.state.forum()?;
        let info = self.forum_info(&forum.list.room).unwrap_or_default();
        let sections = self.sections(&forum.list);
        let post = |thread: &ListedThread| ForumPost {
            tags: info
                .tags
                .iter()
                .filter(|tag| thread.tags.contains(&tag.id))
                .cloned()
                .collect(),
            starter: forum.starters.get(&thread.room).cloned(),
            new: !thread.archived && !thread.opened && created(thread) > forum.read,
            thread: thread.clone(),
        };
        // The tags picked keep the posts with some of them, or all, as the
        // forum's tag setting says, as Discord's client filters its posts.
        let picked = &forum.list.tags;
        let matches_tags = |post: &ForumPost| {
            let has = |tag: &String| post.thread.tags.contains(tag);
            picked.is_empty()
                || match forum.list.match_all {
                    true => picked.iter().all(has),
                    false => picked.iter().any(has),
                }
        };
        let order = |post: &ForumPost| match forum.by_creation {
            true => created(&post.thread),
            false => post.thread.last,
        };
        let mut active: Vec<_> = sections
            .joined
            .iter()
            .chain(&sections.other)
            .map(post)
            .filter(matches_tags)
            .collect();
        active.sort_by_key(|post| (!post.thread.pinned, std::cmp::Reverse(order(post))));
        let mut older: Vec<_> = sections
            .older
            .iter()
            .map(post)
            .filter(matches_tags)
            .collect();
        older.sort_by_key(|post| std::cmp::Reverse(order(post)));
        let found = forum.list.search.as_ref().map(|search| {
            let found = search.found.as_ref()?;
            #[cfg(feature = "discord")]
            let server = self
                .discord_place(&forum.list.room)
                .map(|(server, _, _)| server);
            Some(found.as_ref().map_err(String::clone).map(|found| {
                found
                    .iter()
                    .map(|thread| {
                        let post = post(thread);
                        // Search pages carry no read marks. Use the current snapshot
                        // so opening a result updates its card without another search.
                        #[cfg(feature = "discord")]
                        if let Some(known) = server.and_then(|server| {
                            let (_, id) = discord::parse_room(&thread.room)?;
                            server.channel(id)
                        }) {
                            let mut post = post;
                            post.thread.opened = known.marks.opened;
                            post.thread.unread = known.marks.opened && known.marks.unread;
                            post.new &= !known.marks.opened;
                            return post;
                        }
                        post
                    })
                    .collect()
            }))
        });
        Some(ForumPosts {
            active,
            older,
            found,
        })
    }

    fn forum_info(&self, room: &str) -> Option<ForumInfo> {
        #[cfg(feature = "discord")]
        if let Some((server, Some(channel), _)) = self.discord_place(room)
            && let Some(channel) = server.server.channel(channel)
            && let Some(forum) = channel.forum.as_deref()
        {
            return Some(ForumInfo {
                tags: discord::forum_tags(forum),
                by_creation: forum.by_creation,
                gallery: forum.gallery || channel.media,
                media: channel.media,
                match_all: forum.match_all,
                require_tag: forum.require_tag,
                reaction: forum.reaction.as_ref().map(discord::shown_emoji),
            });
        }
        let _ = room;
        None
    }
}

impl ForumActions for Application {
    fn show_forum(&mut self, room: String) -> Vec<Effect> {
        let archived = self.may(&room, chat::Permission::ReadHistory);
        let info = self.forum_info(&room).unwrap_or_default();
        let (list, mut effects) = ThreadList::open_forum(room.clone(), archived, info.match_all);
        self.state.forum = Some(ForumView {
            list,
            by_creation: info.by_creation,
            gallery: info.gallery,
            shown: CARDS,
            read: self.forum_read(&room),
            ..ForumView::default()
        });
        effects.push(Effect::Backend(Command::Discord(
            DiscordCommand::ViewForum { room },
        )));
        effects.extend(self.ask_starters());
        effects
    }

    fn toggle_forum_tag(&mut self, tag: String) -> Vec<Effect> {
        let known = self.state.forum().is_some_and(|forum| {
            self.forum_info(&forum.list.room)
                .is_some_and(|info| info.tags.iter().any(|known| known.id == tag))
        });
        if !known {
            return vec![];
        }
        self.filter_forum(|tags| match tags.iter().position(|picked| *picked == tag) {
            Some(at) => {
                tags.remove(at);
            }
            None => tags.push(tag),
        })
    }

    fn clear_forum_tags(&mut self) -> Vec<Effect> {
        if self
            .state
            .forum()
            .is_none_or(|forum| forum.list.tags.is_empty())
        {
            return vec![];
        }
        self.filter_forum(Vec::clear)
    }

    fn set_forum_sort(&mut self, by_creation: bool) -> Vec<Effect> {
        let room = self.state.selected.clone();
        match self
            .state
            .forum
            .as_mut()
            .filter(|forum| Some(&forum.list.room) == room.as_ref())
        {
            Some(forum) if forum.by_creation != by_creation => {
                forum.by_creation = by_creation;
                forum.shown = CARDS;
                forum.stalled = false;
                self.ask_starters()
            }
            _ => vec![],
        }
    }

    fn set_forum_gallery(&mut self, gallery: bool) {
        let Some(room) = self.state.forum().map(|forum| forum.list.room.clone()) else {
            return;
        };
        let media = self.forum_info(&room).is_some_and(|info| info.media);
        if let Some(forum) = self.state.forum.as_mut() {
            forum.gallery = media || gallery;
        }
    }

    fn close_forum(&mut self) -> Vec<Effect> {
        match self.state.forum.take() {
            Some(_) => vec![Effect::Backend(Command::Discord(
                DiscordCommand::CloseThreads,
            ))],
            None => vec![],
        }
    }

    fn search_posts(&mut self, query: String) -> Vec<Effect> {
        match self.state.forum.as_mut() {
            Some(forum) => forum.list.search(query),
            None => vec![],
        }
    }

    fn more_posts(&mut self) -> Vec<Effect> {
        let active = self.forum_posts().map_or(0, |posts| posts.active.len());
        let Some(forum) = self.state.forum.as_mut() else {
            return vec![];
        };
        forum.shown += CARDS;
        forum.stalled = false;
        let mut effects = vec![];
        if forum.shown > active {
            effects.extend(forum.list.more());
        }
        effects.extend(self.ask_starters());
        effects
    }

    fn forum_page_came(
        &mut self,
        room: String,
        query: Option<String>,
        tags: &[String],
        offset: u32,
        result: Result<(Vec<ListedThread>, bool), String>,
        starters: PostStarters,
    ) -> Vec<Effect> {
        let Some(forum) = self
            .state
            .forum
            .as_mut()
            .filter(|forum| forum.list.room == room)
        else {
            return vec![];
        };
        forum.starters.extend(starters);
        forum.list.came(query, tags, offset, result);
        self.ask_starters()
    }

    fn posts_came(&mut self, room: String, result: Result<PostStarters, String>) -> Vec<Effect> {
        let Some(forum) = self
            .state
            .forum
            .as_mut()
            .filter(|forum| forum.list.room == room)
        else {
            return vec![];
        };
        let asked = std::mem::take(&mut forum.asking);
        match result {
            Ok(starters) => {
                // One Discord didn't answer for was deleted.
                for post in asked {
                    forum.starters.entry(post).or_insert(None);
                }
                forum.starters.extend(starters);
            }
            Err(error) => {
                tracing::debug!(%error, "a forum's first messages didn't come");
                forum.stalled = true;
            }
        }
        self.ask_starters()
    }

    fn ask_starters(&mut self) -> Vec<Effect> {
        let wanted: Vec<String> = match self.state.forum.as_ref() {
            Some(forum) if forum.asking.is_empty() && !forum.stalled => {
                let posts = self.forum_posts().unwrap_or_default();
                posts
                    .active
                    .iter()
                    .chain(&posts.older)
                    .take(forum.shown)
                    .filter(|post| post.starter.is_none())
                    .take(STARTERS_PER_ASK)
                    .map(|post| post.thread.room.clone())
                    .collect()
            }
            _ => return vec![],
        };
        let Some(forum) = self.state.forum.as_mut().filter(|_| !wanted.is_empty()) else {
            return vec![];
        };
        forum.asking.clone_from(&wanted);
        vec![Effect::Backend(Command::Discord(DiscordCommand::Posts {
            room: forum.list.room.clone(),
            posts: wanted,
        }))]
    }
}

impl ForumHelpers for Application {
    fn filter_forum(&mut self, change: impl FnOnce(&mut Vec<String>)) -> Vec<Effect> {
        let Some(room) = self.state.forum().map(|forum| forum.list.room.clone()) else {
            return vec![];
        };
        let archived = self.may(&room, chat::Permission::ReadHistory);
        let Some(forum) = self.state.forum.as_mut() else {
            return vec![];
        };
        change(&mut forum.list.tags);
        forum.shown = CARDS;
        forum.stalled = false;
        let mut effects = forum.list.reload(archived);
        effects.extend(self.ask_starters());
        effects
    }

    fn forum_read(&self, room: &str) -> u64 {
        #[cfg(feature = "discord")]
        if let Some((server, Some(channel), _)) = self.discord_place(room)
            && let Some(channel) = server.channel(channel)
        {
            return channel.marks.last_read;
        }
        let _ = room;
        0
    }
}

/// When a post was made, as a snowflake: its room id's.
fn created(thread: &ListedThread) -> u64 {
    thread
        .room
        .rsplit(':')
        .next()
        .and_then(|id| id.parse().ok())
        .unwrap_or_default()
}
