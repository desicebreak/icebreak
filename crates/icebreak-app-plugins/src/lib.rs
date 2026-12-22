//! The application's side of the plugin system: what the interface asks the
//! plugins to do, what they report back, and where the events the application
//! already sees reach the plugins that subscribed to them.
//!
//! Nothing here runs while no plugin is enabled. [`super::AppState::plugins`]
//! is `None` then, which is the one check every tap below makes first, and the
//! helper process doesn't exist at all. A tap that costs more than that —
//! building an event, serializing a message — happens only past it.

#![allow(
    hidden_glob_reexports,
    reason = "the behaviour modules share names with the state's, which are `state::plugins::…`"
)]

use crate::prelude::*;
use icebreak_app_state::plugins::PluginState;
use icebreak_app_state::plugins::state::{Notice, PreSend};
use icebreak_app_state::{
    Action as AppAction, Application, Compose, Effect as AppEffect, OverlayAction, PlaceAction,
    SettingsAction,
};
use icebreak_model::ids;
use icebreak_model::network::{Markup, Network};
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::call::{CommandInvocation, HostReturn, ReactionCount};
use icebreak_plugin_api::event::{EventEnvelope, EventKind, Network as PluginNetwork, RoomView};
use icebreak_plugin_api::hook::{AttachmentPending, Draft, LockedEmoji, LockedSticker};
use icebreak_plugin_api::manifest::{CommandDecl, OptionKind};
pub use icebreak_plugin_types::News;
pub use icebreak_plugin_types::{content_type, envelope};
use icebreak_protocol::chat::{Command, RoomCommand};
use icebreak_protocol::chat::{Event, PluginEvent};
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;

pub use account::PluginsAccountActions;
pub use calls::PluginsCallsActions;
pub use compose::{PluginsComposeActions, PluginsComposeUploads};
pub use events::{
    PluginsEventsActions, PluginsEventsPeople, PluginsEventsVoice, PluginsEventsWorld,
};
pub use glue::{PluginsGlueActions, PluginsGlueQueries};
pub use icebreak_app_state::state::plugins::*;
pub use more::key_envelope;
pub use more::{PluginsMoreActions, PluginsMoreCall, PluginsMoreQueries};
pub use page::{PluginsPageActions, PluginsPageMarket, PluginsPageQueries, PluginsPageUpdates};
pub use safe::PluginsSafeActions;

mod actions;
pub mod codecs;
mod files;
mod helpers;
mod shared;

pub use actions::PluginsActions;
pub use files::PluginsFiles;
pub use helpers::PluginsHelpers;
pub use shared::*;

pub mod account;
pub mod calls;
pub mod compose;
pub mod events;
pub mod glue;
pub mod more;
pub mod page;
pub mod safe;

/// What the window asks of this area.
pub trait PluginsQueries {
    /// A route as a person reads it: the channel or server it's about by
    /// name, where this account knows it.
    fn route_words(&self, route: &str) -> String;
    /// The plugins that are on, with whether each runs in `place` (a server's
    /// id or `dms`): what a server's menu lists under Plugins.
    fn plugins_in_place(&self, place: &str) -> Vec<(PluginId, String, bool)>;
}

impl PluginsQueries for Application {
    fn route_words(&self, route: &str) -> String {
        let mut out = Vec::new();
        let mut previous = "";
        for segment in route.split('/') {
            let named = match previous {
                "channels" => self
                    .state
                    .rooms
                    .iter()
                    .find(|room| {
                        ids::split_room(&room.id).is_some_and(|(_, channel)| channel == segment)
                    })
                    .map(|room| format!("#{}", room.name)),
                "guilds" => self
                    .state
                    .servers
                    .iter()
                    .find(|server| {
                        server.id == icebreak_model::ids::server_in(Network::Discord, segment)
                    })
                    .map(|server| server.name.clone()),
                _ => None,
            };
            out.push(named.unwrap_or_else(|| segment.to_owned()));
            previous = segment;
        }
        out.join("/")
    }

    fn plugins_in_place(&self, place: &str) -> Vec<(PluginId, String, bool)> {
        let Some(plugins) = self.state.plugins.as_ref() else {
            return Vec::new();
        };
        let place = icebreak_plugins_store::scopes::Place::named(place);
        plugins
            .listed()
            .into_iter()
            .filter(|listed| listed.enabled)
            .map(|listed| {
                let on = plugins.runs_in(&listed.manifest.id, &place);
                (listed.manifest.id, listed.manifest.name, on)
            })
            .collect()
    }
}

/// The area's traits.
pub mod traits {
    pub use super::{
        PluginsAccountActions, PluginsActions, PluginsCallsActions, PluginsComposeActions,
        PluginsComposeUploads, PluginsEventsActions, PluginsEventsPeople, PluginsEventsVoice,
        PluginsEventsWorld, PluginsFiles, PluginsGlueActions, PluginsGlueQueries,
        PluginsMoreActions, PluginsMoreCall, PluginsMoreQueries, PluginsPageActions,
        PluginsPageMarket, PluginsPageQueries, PluginsPageUpdates, PluginsQueries,
        PluginsSafeActions,
    };
}

/// What the plugins' behaviour may call: the traits of every area below it and its own.
pub mod prelude {
    pub use super::traits::*;
    pub use icebreak_app_account::traits::*;
    pub use icebreak_app_admin::traits::*;
    pub use icebreak_app_conversation::traits::*;
}
