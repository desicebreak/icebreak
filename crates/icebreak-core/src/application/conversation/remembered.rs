//! What the application keeps of a conversation while the person is in another, and which
//! channel each server was left in.

use crate::application::conversation::prelude::*;
use crate::application::{prelude::*, state::prelude::*};

/// What the window asks of this area.
pub trait RememberedQueries {
    /// Each server's last selected channel, by server ID, for an adapter to keep
    /// across runs.
    fn last_channels(&self) -> HashMap<String, String>;
}

#[doc(hidden)]
pub trait RememberedActions {
    /// Shows the open room's members as they came, and for a Discord
    /// server channel, where they fall in its list.
    fn show_members(
        &mut self,
        room: &str,
        members: Result<Vec<ChatMember>, &'static str>,
        rows: Option<MemberRows>,
    );
    /// Keeps the Discord channel on screen as it is, to show again at once.
    fn remember_view(&mut self);
    /// Restore channels kept from [`Self::last_channels`]. A channel selected
    /// during this run wins, and a channel no longer joined is skipped on navigation.
    fn remember_channels(&mut self, channels: HashMap<String, String>);
}

impl RememberedQueries for Application {
    fn last_channels(&self) -> HashMap<String, String> {
        self.last_selected
            .iter()
            .filter_map(|(navigation, room)| match navigation {
                Navigation::Server(server) => Some((server.clone(), room.clone())),
                Navigation::DirectMessages | Navigation::Favorites => None,
            })
            .collect()
    }
}

impl RememberedActions for Application {
    fn show_members(
        &mut self,
        room: &str,
        members: Result<Vec<ChatMember>, &'static str>,
        rows: Option<MemberRows>,
    ) {
        // A list that came stays when a later check finds none came.
        let listed = members.is_err() && matches!(self.state.members, Some(Ok(_)));
        if self.state.selected.as_deref() == Some(room) && !listed {
            self.state.members = Some(members.map(Arc::new));
            self.state.member_rows = rows.map(Arc::new);
            #[cfg(feature = "plugins")]
            {
                self.badges_again = true;
                self.visible_members.clear();
            }
        }
    }

    fn remember_view(&mut self) {
        let Some(room) = self.state.selected.clone() else {
            return;
        };
        if !self.state.shows_text()
            || !self.state.room_ready
            || self.state.preview
            || Network::of(&room) != Network::Discord
        {
            return;
        }
        self.shown.retain(|shown| shown.room != room);
        // A window of older messages goes; the room shows its newest again.
        if self.state.detached || self.focusing {
            return;
        }
        self.shown.push(Shown {
            room,
            messages: Arc::new(shelved(&self.state.messages)),
            members: self.state.members.clone(),
            member_rows: self.state.member_rows.clone(),
        });
        if self.shown.len() > SHOWN {
            self.shown.remove(0);
        }
    }

    fn remember_channels(&mut self, channels: HashMap<String, String>) {
        for (server, room) in channels {
            self.last_selected
                .entry(Navigation::Server(server))
                .or_insert(room);
        }
    }
}

/// A closed channel's recent message metadata, ready to show on reopening.
/// Preview ownership stays in the backend's shared byte-bounded cache.
/// Rows without previews stay shared with the timeline.
pub(crate) fn shelved(messages: &[Arc<ChatMessage>]) -> Vec<Arc<ChatMessage>> {
    let mut kept = messages[messages.len().saturating_sub(discord::KEPT_MESSAGES)..].to_vec();
    for message in &mut kept {
        if message
            .attachments
            .iter()
            .any(|file| file.preview.is_some())
        {
            for attachment in &mut Arc::make_mut(message).attachments {
                attachment.preview = None;
            }
        }
    }
    kept
}
