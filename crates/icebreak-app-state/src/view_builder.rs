//! An account's view made by hand, as a network would publish it, for tests
//! that show rooms and servers without a network behind them.

use std::sync::Arc;

use icebreak_model::{
    chat::{ChatRoom, ChatServer, RoomIndex},
    network::Network,
};
use icebreak_protocol::chat::{AccountEvent, AccountView, Connection, Event, SignedIn};

/// Builds an [`AccountView`]: online, with no rooms until given some.
pub struct ViewBuilder(AccountView);

impl ViewBuilder {
    pub fn new(network: Network) -> Self {
        let mut view = AccountView::new(network);
        view.status = Connection::Online;
        Self(view)
    }

    /// The account signed in as `user` through Icebreak's own sign-in, as
    /// a Matrix account does, trusted.
    #[must_use]
    pub fn signed_in(mut self, user: &str) -> Self {
        self.0.user = Some(user.to_owned());
        self.0.signed_in = Some(SignedIn {
            user: user.to_owned(),
            trusted: true,
            storage: "test",
        });
        self
    }

    #[must_use]
    pub fn rooms(mut self, rooms: impl IntoIterator<Item = ChatRoom>) -> Self {
        self.0.rooms = rooms.into_iter().map(Arc::new).collect();
        self
    }

    #[must_use]
    pub fn servers(mut self, servers: impl IntoIterator<Item = ChatServer>) -> Self {
        self.0.servers = servers.into_iter().map(Arc::new).collect();
        self
    }

    pub fn build(self) -> Arc<AccountView> {
        Arc::new(self.0)
    }

    /// The view, as the event that brings it.
    pub fn event(self) -> Event {
        let view = self.build();
        Event::Account(view.network, AccountEvent::View(view))
    }
}

/// The event of a Matrix account's view listing `rooms` and `servers`.
pub fn matrix_lists(
    rooms: impl IntoIterator<Item = ChatRoom>,
    servers: impl IntoIterator<Item = ChatServer>,
) -> Event {
    ViewBuilder::new(Network::Matrix)
        .rooms(rooms)
        .servers(servers)
        .event()
}

/// [`matrix_lists`], of the lists a [`RoomIndex`] holds.
pub fn matrix_index(index: RoomIndex) -> Event {
    matrix_lists(index.rooms, index.servers)
}
