//! What the plugin system reports back, and what the application's own events
//! look like to a plugin.
//!
//! [`Application::plugins_news`] is where a notice becomes an effect: a held
//! send, a plugin's status, a fetched marketplace page, the answer to a call.
//! The rest are the taps on the event path — a timeline row that came, a person
//! whose presence moved, a voice state that changed — which build the envelope a
//! subscribed plugin is sent, and nothing at all while none is.

mod free;
mod helpers;
mod news;
mod people;
mod voice;
mod world;

use super::*;
use free::for_plugin;
use helpers::PluginsEventsHelpers;
use icebreak_app_state::state::plugins::events::OLD_ACCOUNT;

pub use free::{decorate_request, plugin_account, voice_moves};
pub use news::PluginsEventsActions;
pub use people::PluginsEventsPeople;
pub use voice::PluginsEventsVoice;
pub use world::PluginsEventsWorld;
