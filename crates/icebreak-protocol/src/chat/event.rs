use super::*;

mod account;
mod apps;
mod expression;
mod media;
mod people;
#[cfg(feature = "plugins")]
mod plugin;
mod room;
mod server;

pub use account::AccountEvent;
pub use apps::AppsEvent;
pub use expression::ExpressionEvent;
pub use media::MediaEvent;
pub use people::PeopleEvent;
#[cfg(feature = "plugins")]
pub use plugin::PluginEvent;
pub use room::RoomEvent;
pub use server::ServerEvent;

/// What the networks and voice say to the UI, by area: each area's events
/// are an enum of their own.
pub enum Event {
    Room(RoomEvent),
    People(PeopleEvent),
    Server(ServerEvent),
    Expressions(ExpressionEvent),
    Apps(AppsEvent),
    Media(MediaEvent),
    /// What the account on a network says: each network runs one.
    Account(Network, AccountEvent),
    Voice(voice::State),
    /// A new message to notify the person of.
    Notify(Notification),
    Error(String),
    #[cfg(feature = "plugins")]
    Plugin(PluginEvent),
}

macro_rules! from_area {
    ($($area:ident($event:ty)),* $(,)?) => {
        $(impl From<$event> for Event {
            fn from(event: $event) -> Self {
                Self::$area(event)
            }
        })*
    };
}

from_area!(
    Room(RoomEvent),
    People(PeopleEvent),
    Server(ServerEvent),
    Expressions(ExpressionEvent),
    Apps(AppsEvent),
    Media(MediaEvent),
    Voice(voice::State),
);

#[cfg(feature = "plugins")]
from_area!(Plugin(PluginEvent));
