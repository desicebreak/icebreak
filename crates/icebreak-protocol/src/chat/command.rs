use super::*;

/// How loading history ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum History {
    /// It's in the timeline. With `start` the room's first message is
    /// loaded, so there's nothing before it; with `present` its newest is,
    /// so the timeline follows live messages. Without `present` it's a
    /// window of older messages, which live ones don't go in.
    Loaded { start: bool, present: bool },
    /// It failed, and [`RoomEvent::RoomError`] said why.
    Failed,
}

/// Which history a page loaded; see [`RoomEvent::HistoryLoaded`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// [`RoomCommand::Earlier`].
    Earlier,
    /// [`RoomCommand::Later`].
    Later,
    /// [`RoomCommand::Around`].
    Around,
    /// What's kept of a Discord channel shows, with its newest page on its way,
    /// which may bring messages newer than those: a "New" divider waits for it.
    Kept,
    /// The newest page of a Discord channel, as it opens or loads again:
    /// what shows of it by then is all there is.
    Latest,
}

/// How a message goes, besides what it says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SendOptions {
    /// A reply that doesn't notify the person it replies to.
    pub quiet_reply: bool,
    /// A message that notifies nobody, as Discord's `@silent` sends it.
    pub silent: bool,
}

mod account;
mod apps;
mod expression;
mod media;
mod people;
#[cfg(feature = "plugins")]
mod plugin;
mod room;
mod server;

pub use account::AccountCommand;
pub use apps::AppsCommand;
pub use expression::ExpressionCommand;
pub use media::MediaCommand;
pub use people::PeopleCommand;
#[cfg(feature = "plugins")]
pub use plugin::PluginCommand;
pub use room::RoomCommand;
pub use server::ServerCommand;

/// What the UI asks of the networks and voice, by area: each area's
/// commands are an enum of their own. [`Command::route`] decides which
/// network carries out each one.
#[derive(Clone)]
pub enum Command {
    Voice(voice::Command),
    Room(RoomCommand),
    People(PeopleCommand),
    Server(ServerCommand),
    Expressions(ExpressionCommand),
    Apps(AppsCommand),
    Media(MediaCommand),
    Account(AccountCommand),
    #[cfg(feature = "plugins")]
    Plugin(PluginCommand),
}

macro_rules! from_area {
    ($($area:ident($command:ty)),* $(,)?) => {
        $(impl From<$command> for Command {
            fn from(command: $command) -> Self {
                Self::$area(command)
            }
        })*
    };
}

from_area!(
    Voice(voice::Command),
    Room(RoomCommand),
    People(PeopleCommand),
    Server(ServerCommand),
    Expressions(ExpressionCommand),
    Apps(AppsCommand),
    Media(MediaCommand),
    Account(AccountCommand),
);

#[cfg(feature = "plugins")]
from_area!(Plugin(PluginCommand));

/// Who carries out a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Voice,
    Matrix,
    Discord,
    Fluxer,
    /// Every network, each for its own rooms.
    Every,
}

impl Route {
    /// The network whose room or account an id names.
    fn of(id: &str) -> Self {
        Self::of_network(Network::of(id))
    }

    fn of_network(network: Network) -> Self {
        match network {
            Network::Discord => Self::Discord,
            Network::Matrix => Self::Matrix,
            Network::Fluxer => Self::Fluxer,
        }
    }
}

impl Command {
    /// Which network a command is for: the one whose room or account it
    /// names, every network when it changes which room is open, and
    /// Discord for the commands only it carries out.
    pub fn route(&self) -> Route {
        match self {
            Self::Voice(_) => Route::Voice,
            Self::Room(command) => command.route(),
            Self::People(command) => command.route(),
            Self::Media(command) => command.route(),
            Self::Account(command) => command.route(),
            Self::Server(_) | Self::Expressions(_) | Self::Apps(_) => Route::Discord,
            #[cfg(feature = "plugins")]
            Self::Plugin(_) => Route::Discord,
        }
    }
}
