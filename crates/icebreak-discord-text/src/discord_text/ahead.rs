//! The pictures of conversations loaded ahead of their opening, on disk
//! before they're asked for.

use super::{Chat, Done};

/// The conversation whose messages `done` brought.
pub(super) fn loaded(done: &Done) -> Option<String> {
    match done {
        Done::History {
            room,
            result: Ok(_),
            ..
        }
        | Done::Ahead {
            room,
            result: Ok(_),
            ..
        } => Some(room.clone()),
        _ => None,
    }
}

impl Chat {
    /// Goes on loading what the sidebar shows, and what a connection made
    /// while Icebreak was hidden left for when it shows.
    pub(super) fn load_ahead(&mut self) {
        if !icebreak_discord_api::media_policy::hidden()
            && std::mem::take(&mut self.channels.in_view.held)
        {
            let snapshot = self.discord.snapshots().borrow().clone();
            if snapshot.status == icebreak_discord_proto::snapshot::Status::Online {
                self.channels.prefetch(&snapshot, &self.discord, &self.done);
            }
        }
        self.channels.next_guess(&self.discord, &self.done);
    }

    /// Has the pictures `room` opens on on disk, so it opens with them. The
    /// open one's are already asked for as they show.
    pub(super) fn pictures_ahead(&mut self, room: Option<String>) {
        let Some(room) = room else { return };
        let count = icebreak_discord_api::media_policy::current().nearby;
        if count == 0 || self.channels.is_open(&room) {
            return;
        }
        let Some(channel) = self.channels.get_mut(&room) else {
            return;
        };
        let urls = self
            .discord
            .with_names(|names| channel.media_ahead(names, count));
        if !urls.is_empty() {
            self.pictures.nearby(&self.discord, urls);
        }
    }
}
