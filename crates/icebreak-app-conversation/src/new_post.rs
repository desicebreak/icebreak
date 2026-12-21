//! Posting in a Discord forum, as the form at the top of Discord's forum
//! does: a title, up to five of the forum's tags, and a first message of
//! text, files or both. The form keeps what was written while other rooms
//! show, and shows again with its forum; the files are the forum's staged
//! ones. Once Discord makes the post, it opens beside the forum.

use crate::prelude::*;
use crate::*;
use icebreak_app_state::state::new_post::{NewPost, POST_TAGS, POST_TITLE_LIMIT};
use icebreak_model::chat::ForumTag;
use icebreak_model::chat::{OutgoingFile, Permission};

/// What the window asks of this area.
pub trait NewPostQueries {
    /// Whether this account may post in the forum on screen, as Discord's
    /// client decides: with Send Messages there, while Discord is connected.
    fn can_post(&self) -> bool;
    /// The tags a post in a forum, by room id, may take, in its order: the
    /// moderated ones only with Manage Threads.
    fn post_tags(&self, room: &str) -> Vec<ForumTag>;
}

#[doc(hidden)]
pub trait NewPostActions {
    /// Opens the form at the top of the forum on screen, as its New Post
    /// button does, with what was written there before.
    fn open_new_post(&mut self);
    /// Writes the form's title, as a single line of at most
    /// [`POST_TITLE_LIMIT`] characters, or its message.
    fn write_new_post(&mut self, title: Option<String>, body: Option<String>);
    /// Gives the post a tag, by id, or takes it away; at most
    /// [`POST_TAGS`], of those it may take.
    fn toggle_post_tag(&mut self, tag: String);
    /// Makes the post the form describes, as its Post button does, unless
    /// it lacks a title, a message, or a tag the forum requires.
    fn create_post(&mut self) -> Vec<Effect>;
    /// Closes the form, as its close button does, asking first when
    /// something was written in it; with `sure`, closes it anyway, and its
    /// files go.
    fn close_new_post(&mut self, sure: bool);
    /// The post was made: it opens beside its forum, now if it lists, as
    /// Discord tells of it before answering, else once it does.
    fn forum_posted(&mut self, room: String, result: Result<String, String>) -> Vec<Effect>;
}

impl NewPostQueries for Application {
    fn can_post(&self) -> bool {
        self.state.forum().is_some()
            && self
                .state
                .selected_room()
                .is_some_and(|room| self.state.writable(room))
    }

    fn post_tags(&self, room: &str) -> Vec<ForumTag> {
        let manages = self.may(room, Permission::ManageThreads);
        let mut tags = self.forum_info(room).unwrap_or_default().tags;
        tags.retain(|tag| manages || !tag.moderated);
        tags
    }
}

impl NewPostActions for Application {
    fn open_new_post(&mut self) {
        if !self.can_post() {
            return;
        }
        let Some(room) = self.state.selected.clone() else {
            return;
        };
        match &mut self.state.new_post {
            Some(post) if post.room == room => post.leaving = false,
            post => {
                *post = Some(NewPost {
                    room,
                    ..NewPost::default()
                });
            }
        }
    }

    fn write_new_post(&mut self, title: Option<String>, body: Option<String>) {
        let Some(post) = self.state.new_post.as_mut().filter(|post| !post.posting) else {
            return;
        };
        if let Some(title) = title {
            post.title = title
                .replace(['\n', '\r'], " ")
                .chars()
                .take(POST_TITLE_LIMIT)
                .collect();
        }
        if let Some(body) = body {
            post.body = body;
        }
        post.error = None;
    }

    fn toggle_post_tag(&mut self, tag: String) {
        let Some(room) = self.state.new_post().map(|post| post.room.clone()) else {
            return;
        };
        let allowed = self.post_tags(&room).iter().any(|known| known.id == tag);
        let Some(post) = self.state.new_post.as_mut().filter(|post| !post.posting) else {
            return;
        };
        if let Some(index) = post.tags.iter().position(|chosen| *chosen == tag) {
            post.tags.remove(index);
        } else if allowed && post.tags.len() < POST_TAGS {
            post.tags.push(tag);
        }
        post.error = None;
    }

    fn create_post(&mut self) -> Vec<Effect> {
        let Some(room) = self
            .state
            .new_post()
            .filter(|post| !post.posting)
            .map(|post| post.room.clone())
        else {
            return vec![];
        };
        let require_tag = self.forum_info(&room).is_some_and(|info| info.require_tag);
        let files: Vec<OutgoingFile> = self
            .state
            .staged
            .get(&room)
            .into_iter()
            .flatten()
            .map(OutgoingFile::from)
            .collect();
        let can_attach = self
            .state
            .rooms
            .iter()
            .any(|listed| listed.id == room && listed.can_attach);
        let Some(post) = self.state.new_post.as_mut() else {
            return vec![];
        };
        let title = post.title.trim().to_owned();
        let problem = if title.is_empty() {
            Some("A title is required")
        } else if !files.is_empty() && !can_attach {
            Some("You don't have permission to attach files here.")
        } else if post.body.trim().is_empty() && files.is_empty() {
            Some("A message is required")
        } else if require_tag && post.tags.is_empty() {
            Some("A tag is required to create a post in this channel")
        } else {
            None
        };
        if let Some(problem) = problem {
            post.error = Some(problem.into());
            return vec![];
        }
        post.posting = true;
        post.error = None;
        post.sent = files.iter().map(|file| file.path.clone()).collect();
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::PostInForum {
                room,
                title,
                tags: post.tags.clone(),
                body: post.body.trim_end().to_owned(),
                files,
            },
        ))]
    }

    fn close_new_post(&mut self, sure: bool) {
        let Some(post) = self.state.new_post.as_mut().filter(|post| !post.posting) else {
            return;
        };
        let staged = self
            .state
            .staged
            .get(&post.room)
            .is_some_and(|files| !files.is_empty());
        let written = !post.title.trim().is_empty() || !post.body.trim().is_empty();
        if (written || staged) && !sure {
            post.leaving = true;
        } else {
            self.state.staged.remove(&post.room);
            self.state.new_post = None;
        }
    }

    fn forum_posted(&mut self, room: String, result: Result<String, String>) -> Vec<Effect> {
        let Some(post) = self
            .state
            .new_post
            .as_mut()
            .filter(|post| post.room == room && post.posting)
        else {
            return vec![];
        };
        match result {
            Ok(made) => {
                let sent = std::mem::take(&mut post.sent);
                self.state.new_post = None;
                if let Some(staged) = self.state.staged.get_mut(&room) {
                    staged.retain(|file| !sent.contains(&file.path));
                }
                if self.state.selected.as_ref() != Some(&room) {
                    return vec![];
                }
                if self.state.rooms.iter().any(|listed| listed.id == made) {
                    return self.open_aside(made);
                }
                self.pending_aside = Some(made);
                vec![]
            }
            Err(error) => {
                post.posting = false;
                post.error = Some(error);
                vec![]
            }
        }
    }
}
