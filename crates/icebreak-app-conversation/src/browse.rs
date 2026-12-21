//! Discord's Browse Channels for a Community server: every channel this
//! account sees, by category, each with a box ticked while its channel list
//! follows it, and each category with a switch that follows every channel in
//! it. It opens from the top of the server's channel list in place of a
//! conversation, as Discord's client opens it. Ticking a box follows the
//! channel and lists only the channels followed, turning Show All Channels
//! off; with none followed yet, every box shows ticked, and clearing one
//! follows all the others. The rows are kept only while it shows.

use crate::prelude::*;
use crate::*;
use icebreak_app_state::state::browse::{BrowseChannels, BrowsedChannel};
use icebreak_model::chat::FollowChange;

#[doc(hidden)]
pub trait BrowseActions {
    /// Opens Browse Channels for the server navigated to, a Community
    /// server, in place of its conversation.
    fn open_browse(&mut self) -> Vec<Effect>;
    /// Shows Discord's latest word on Browse Channels, or closes it when
    /// the server no longer offers it.
    #[cfg(feature = "discord")]
    fn refresh_browse(&mut self);
    /// Ticks a channel's box in Browse Channels, or a category's switch,
    /// or clears it, as Discord's client does: with Show All Channels on,
    /// it turns it off too, and with none followed yet, follows every
    /// channel this account sees but one cleared. The boxes change when
    /// Discord confirms it.
    fn browse_follow(&self, room: String, follow: bool) -> Vec<Effect>;
}

trait BrowseHelpers {
    /// A server's rows in Browse Channels: its channels this account sees,
    /// not threads, under their categories, in the order its channel list
    /// has them.
    fn browse_rows(&self, server: &str) -> Option<Vec<BrowsedChannel>>;
}

impl BrowseActions for Application {
    fn open_browse(&mut self) -> Vec<Effect> {
        let Navigation::Server(server) = self.state.navigation.clone() else {
            return vec![];
        };
        if self.state.browse.is_some() || !self.state.offers_browse(&server) {
            return vec![];
        }
        let previous = self.state.place();
        let effects = self.deselect();
        self.state.browse = self
            .browse_rows(&server)
            .map(|rows| BrowseChannels { server, rows });
        if let Some(browse) = &self.state.browse
            && !self.state.nav_walking
        {
            self.state
                .record_visit(previous, &HistoryPlace::Browse(browse.server.clone()));
        }
        effects
    }

    #[cfg(feature = "discord")]
    fn refresh_browse(&mut self) {
        let Some(server) = self
            .state
            .browse
            .as_ref()
            .map(|browse| browse.server.clone())
        else {
            return;
        };
        let rows = self
            .state
            .offers_browse(&server)
            .then(|| self.browse_rows(&server))
            .flatten();
        match rows {
            Some(rows) => {
                if let Some(browse) = self.state.browse.as_mut()
                    && browse.rows != rows
                {
                    browse.rows = rows;
                }
            }
            None => self.state.browse = None,
        }
    }

    fn browse_follow(&self, room: String, follow: bool) -> Vec<Effect> {
        let Some(row) = self
            .state
            .browse
            .as_ref()
            .and_then(|browse| browse.rows.iter().find(|row| row.id == room))
        else {
            return vec![];
        };
        if row.followed == follow || row.by_category || !self.state.discord().online {
            return vec![];
        }
        let server = ids::server_of(&room).map(str::to_owned);
        match self.state.directory_of(&room).browse_follow(&room, follow) {
            Some(FollowChange::Channel(flags)) => {
                vec![Effect::Backend(Command::Room(RoomCommand::FollowChannel {
                    room,
                    flags,
                }))]
            }
            Some(FollowChange::Server { flags, follow }) => match server {
                Some(server) => vec![Effect::Backend(Command::Server(
                    ServerCommand::ShowAllChannels {
                        server,
                        flags,
                        follow,
                    },
                ))],
                None => vec![],
            },
            None => vec![],
        }
    }
}

impl BrowseHelpers for Application {
    fn browse_rows(&self, server: &str) -> Option<Vec<BrowsedChannel>> {
        self.state.directory_of(server).browse_rows(server)
    }
}
