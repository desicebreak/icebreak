//! What a network's links name, as data the window opens without knowing
//! the network: the place a link leads to, and the link as one word.

/// A place in a network that one of its links names. Ids are Icebreak's,
/// as the rooms and servers of the state carry them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTarget {
    /// A room, and from it an item (a message) to show.
    Room { id: String, item: Option<String> },
    /// Direct messages, whichever conversation.
    DirectMessages,
    /// A server, without naming a room.
    Server(String),
    /// A server's invite, by its code.
    Invite(String),
    /// A server's scheduled event.
    Event { server: String, event: String },
    /// A gift, such as a subscription, by its code.
    Gift(String),
    /// Authorizing an application, by the query of its link.
    OAuth(String),
    /// A person's profile, by their id on the network.
    Profile(String),
}

/// A link a network can open itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linked {
    pub target: LinkTarget,
    /// The link as the URL standard writes it: a space or another
    /// character a URL can't hold comes percent-encoded, so it passes on
    /// as one word.
    pub written: String,
}
