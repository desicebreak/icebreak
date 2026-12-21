//! The calls that move the person: status, rooms, profiles and the panes beside them.

use super::*;
use icebreak_app_state::plugins::state::AppCall;

pub(super) trait PluginsCallsPlaces {
    /// The calls that move the person: status, rooms, profiles and the panes beside them.
    fn plugins_call_places(
        &mut self,
        plugin: &icebreak_plugin_api::PluginId,
        request: AppCall,
        done: HostReturn,
    ) -> (Vec<AppEffect>, HostReturn);
}

impl PluginsCallsPlaces for Application {
    fn plugins_call_places(
        &mut self,
        _plugin: &icebreak_plugin_api::PluginId,
        request: AppCall,
        done: HostReturn,
    ) -> (Vec<AppEffect>, HostReturn) {
        match request {
            // The curated actions of PLAN §17.2. Each goes where the person's
            // own click goes, so the token, the rate limiter and this
            // account's permissions stay where they are.
            AppCall::SetStatus { status } => match self.ready_for_discord() {
                Ok(()) => match icebreak_model::chat::AccountPresence::from_wire(&status) {
                    Some(status) => (self.dispatch(AppAction::SetStatus(status)), done),
                    None => (
                        Vec::new(),
                        HostReturn::Error {
                            message: "Unknown Discord status".into(),
                        },
                    ),
                },
                Err(message) => (Vec::new(), HostReturn::Error { message }),
            },
            AppCall::SetCustomStatus {
                emoji,
                text,
                clear_after,
            } => answered(self.plugin_status(emoji, text, clear_after)),
            // The game Discord sees this account play; a plugin's own
            // activity is `activity.set`, which `plugins_ask` carries out.
            AppCall::SetActivity { enabled } => match self.ready_for_discord() {
                Ok(()) => (self.dispatch(AppAction::ShowGame(enabled)), done),
                Err(message) => (Vec::new(), HostReturn::Error { message }),
            },
            AppCall::MarkRead { room } => match self.listed_place(&room) {
                true => (
                    self.dispatch(AppAction::MarkRead(self.plugin_place(&room))),
                    done,
                ),
                false => (Vec::new(), not_listed(&room)),
            },
            AppCall::SetMute { room, muting } => {
                if !self.listed_place(&room) {
                    return (Vec::new(), not_listed(&room));
                }
                let room = self.plugin_place(&room);
                // A conversation is muted through its own menu, and a channel
                // or a server through its notifications, as each does when a
                // person picks Mute.
                let mut effects = self.dispatch(AppAction::Place(PlaceAction::MuteDm {
                    room: room.clone(),
                    muting: Self::plugin_muting(muting),
                }));
                if effects.is_empty() {
                    effects = self.dispatch(AppAction::Place(PlaceAction::ChangeNotifications {
                        place: room,
                        change: icebreak_model::chat::NotificationChange::Mute(
                            Self::plugin_muting(muting),
                        ),
                    }));
                }
                (effects, done)
            }
            AppCall::OpenRoom { room } => match self.listed_place(&room) {
                true => (
                    self.dispatch(AppAction::Open(self.plugin_place(&room))),
                    done,
                ),
                false => (Vec::new(), not_listed(&room)),
            },
            AppCall::OpenProfile { person, server } => {
                if let Some(server) = server.as_deref()
                    && self.plugin_server(server).is_none()
                {
                    return (Vec::new(), not_listed(server));
                }
                let person = person
                    .strip_prefix("discord:")
                    .unwrap_or(&person)
                    .to_owned();
                (
                    self.dispatch(AppAction::ShowProfile {
                        user: person,
                        large: true,
                    }),
                    done,
                )
            }
            // Beside the conversation, where a thread opens: a room a plugin
            // shows there stays while other rooms show, as split view.
            AppCall::OpenBeside { room } => match self.open_beside(room) {
                Ok(effects) => (effects, done),
                Err(message) => (Vec::new(), HostReturn::Error { message }),
            },
            AppCall::CloseBeside => {
                let open = self.state.aside.is_some();
                (
                    self.close_aside(),
                    HostReturn::Ok(serde_json::Value::Bool(open)),
                )
            }
            AppCall::SwapBeside => match self.swap_beside() {
                Ok(effects) => (effects, done),
                Err(message) => (Vec::new(), HostReturn::Error { message }),
            },
            AppCall::OpenRoleSettings { server, role } => {
                let Some(guild) = self.plugin_server(&server) else {
                    return (Vec::new(), not_listed(&server));
                };
                let mut effects =
                    self.dispatch(AppAction::Settings(SettingsAction::OpenServerSettings(
                        icebreak_model::ids::server_in(Network::Discord, &guild),
                    )));
                if self.state.server_settings.is_none() {
                    return (
                        effects,
                        HostReturn::Error {
                            message: format!(
                                "this account can't open the settings of server {guild}"
                            ),
                        },
                    );
                }
                effects.extend(self.dispatch(AppAction::Settings(
                    SettingsAction::ServerSettingsSection(
                        icebreak_protocol::chat::SettingsSection::Roles,
                    ),
                )));
                effects.extend(self.dispatch(AppAction::Settings(SettingsAction::Roles(
                    icebreak_app_state::RoleInput::Open(Some(role)),
                ))));
                (effects, done)
            }
            AppCall::StartReply { room, message } => {
                answered(self.plugin_compose(&room, &message, false))
            }
            AppCall::StartEdit { room, message } => {
                answered(self.plugin_compose(&room, &message, true))
            }
            AppCall::Reactors { room, message } => {
                // The reactions a message has are held for the conversation on
                // screen, which is the one whose messages Icebreak keeps.
                if self.state.message(&message).is_none()
                    || self.state.room_of(&message).map(String::as_str) != Some(room.as_str())
                {
                    return (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!(
                                "{message} isn't a message the open conversation holds"
                            ),
                        },
                    );
                }
                let reactions: Vec<ReactionCount> = self
                    .state
                    .message(&message)
                    .map(|held| {
                        held.reactions
                            .iter()
                            .map(|reaction| ReactionCount {
                                // `name:id` for a custom emoji, from the
                                // message's own emoji, as every other call
                                // and event names one.
                                emoji: held
                                    .emoji
                                    .iter()
                                    .find(|known| known.text == reaction.key)
                                    .map_or_else(
                                        || reaction.key.clone(),
                                        |known| {
                                            format!("{}:{}", known.text.trim_matches(':'), known.id)
                                        },
                                    ),
                                key: reaction.key.clone(),
                                count: reaction.count as u64,
                                me: reaction.mine,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                match serde_json::to_value(reactions) {
                    Ok(value) => (Vec::new(), HostReturn::Ok(value)),
                    Err(error) => (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!("could not write the reactions: {error}"),
                        },
                    ),
                }
            }
            AppCall::PauseInvites {
                server,
                invites,
                dms,
                hours,
            } => answered(self.plugin_pause_invites(
                &self.plugin_place(&server),
                invites,
                dms,
                hours,
            )),
            AppCall::AddEmoji {
                server,
                name,
                image,
            } => answered(self.plugin_add_emoji(&self.plugin_place(&server), &name, &image)),
            AppCall::AddSticker {
                server,
                name,
                tags,
                description,
                image,
            } => answered(self.plugin_add_sticker(
                &self.plugin_place(&server),
                &name,
                &tags,
                &description,
                &image,
            )),
            _ => unreachable!("`plugins_call` routes only these"),
        }
    }
}
