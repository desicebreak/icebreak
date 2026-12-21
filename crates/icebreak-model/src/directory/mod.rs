//! The rare, account-wide questions the app asks of a network's own records:
//! who people are in a server, what a server's roles and settings let this
//! account do, how its channels are laid out, and the emoji and stickers it
//! offers. Menus and dialogs ask as they open; nothing asks per frame.
//!
//! A network answers from what it already holds: Discord's snapshot is its
//! directory, so publishing an account's view shares the snapshot and copies
//! nothing. Each answer defaults to "unknown", which a network without that
//! kind of record keeps.
//!
//! The questions are split by area, one trait each; [`Directory`] is all of
//! them. Code that asks brings the area's trait into scope, as
//! `use icebreak_model::directory::prelude::*` does for all of them.
//!
//! Ids are the app's ([`crate::ids`]): a server's or a room's as its list
//! has it, a person's as their sender id without the prefix.

mod apps;
mod channels;
mod expressions;
mod people;
mod servers;
mod threads;

use std::any::Any;

pub use apps::Apps;
pub use channels::Channels;
pub use expressions::{Expressions, ListToken};
pub use people::People;
pub use servers::Servers;
pub use threads::Threads;

/// The area traits, to call a directory's answers through.
pub mod prelude {
    pub use super::{
        Apps as _, Channels as _, Directory, Expressions as _, People as _, Servers as _,
        Threads as _,
    };
}

/// What an account knows of the people and places it can see, asked when
/// a menu or a dialog needs it.
pub trait Directory:
    Apps + Channels + Expressions + People + Servers + Threads + Any + Send + Sync
{
    /// The records themselves, for the code that still reads a network's
    /// own types until they move into the network's crates.
    fn as_any(&self) -> &dyn Any;
}

/// A directory that knows nothing, for a network that keeps no records of
/// its own, and before an account has said anything.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoDirectory;

impl Apps for NoDirectory {}
impl Channels for NoDirectory {}
impl Expressions for NoDirectory {}
impl People for NoDirectory {}
impl Servers for NoDirectory {}
impl Threads for NoDirectory {}

impl Directory for NoDirectory {
    fn as_any(&self) -> &dyn Any {
        self
    }
}
