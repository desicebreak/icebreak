//! The admin area: server and channel settings, places, and moving them around.

pub mod arrange;
pub mod channel_settings;
pub mod places;
pub mod server_settings;

pub use channel_settings::{channel_groups, channel_permission};
pub use server_settings::emoji_name;

/// The area's traits.
pub mod traits {
    pub use super::arrange::{ArrangeActions, ArrangeQueries};
    pub use super::channel_settings::{ChannelSettingsActions, ChannelSettingsQueries};
    pub use super::places::{PlacesActions, PlacesQueries};
    pub use super::server_settings::{
        ServerSettingsActions, ServerSettingsExpressionsActions, ServerSettingsExpressionsQueries,
        ServerSettingsExtrasActions, ServerSettingsOwnershipActions,
        ServerSettingsOwnershipQueries, ServerSettingsPeopleInputActions, ServerSettingsQueries,
        ServerSettingsRoleInputActions, ServerSettingsRoleInputQueries,
        ServerSettingsSoundboardActions,
    };
}
