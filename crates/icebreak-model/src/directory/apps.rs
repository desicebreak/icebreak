//! Where apps' commands are used, and the apps' pictures.

use crate::commands::{CommandApp, Place};

/// What an account knows of the apps its commands come from.
pub trait Apps {
    /// Where a room is, as far as which commands may be used there goes.
    fn command_place<'a>(&'a self, room: &'a str) -> Option<Place<'a>> {
        let _ = room;
        None
    }

    /// The address of an app's icon, or of its bot's picture when it has none.
    fn app_icon(&self, app: &CommandApp) -> Option<String> {
        let _ = app;
        None
    }
}
