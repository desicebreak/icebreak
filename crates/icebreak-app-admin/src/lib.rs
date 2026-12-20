//! The admin area: server and channel settings, places, and moving them around.

use icebreak_app_state::prelude::*;

pub mod arrange;
pub mod channel_settings;
pub mod places;
pub mod server_settings;

pub use channel_settings::{channel_groups, channel_permission};
pub use server_settings::emoji_name;

/// The area's traits.
pub mod traits {
    pub use super::arrange::{ArrangeActions, ArrangeQueries};
    pub use super::channel_settings::{
        ChannelSettingsActions, ChannelSettingsInputActions, ChannelSettingsQueries,
    };
    pub use super::places::{PlacesActions, PlacesChannelActions, PlacesQueries};
    pub use super::server_settings::{
        ServerSettingsActions, ServerSettingsExpressionsActions, ServerSettingsExpressionsQueries,
        ServerSettingsExtrasActions, ServerSettingsOwnershipActions,
        ServerSettingsOwnershipQueries, ServerSettingsPeopleInputActions, ServerSettingsQueries,
        ServerSettingsRoleInputActions, ServerSettingsRoleInputQueries, ServerSettingsSaveActions,
        ServerSettingsSoundboardActions,
    };
}

/// What this area's behaviour may call: the traits of the areas below it and its own.
pub mod prelude {
    pub use super::traits::*;
    pub use icebreak_app_conversation::prelude::*;
}
