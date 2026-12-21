use super::*;
use icebreak_plugins_store::registry::Entry;

impl Session {
    pub(super) fn answer_preferences(
        &mut self,
        shared: &Shared,
        plugin: &PluginId,
        call: HostCall,
        entry: &Entry,
    ) -> HostReturn {
        let permissions = &entry.manifest.permissions;
        let method = call.method.as_str();
        match method {
            call::method::UI_PICKER_OPTIONS => {
                let request = match call.parse::<call::PickerOptions>() {
                    Ok(request) => request,
                    Err(error) => return wrong_payload(method, error),
                };
                // How the picker behaves is `ui.modify`'s; offering emoji and
                // stickers this account can't use, for a send hook to turn
                // into links, is `messages.intercept`'s, the grant to change
                // what is sent. `{}` takes back what the plugin asked under
                // either.
                let holds = |capability| {
                    icebreak_plugins_store::permissions::check(permissions, capability)
                };
                let denied = if request == call::PickerOptions::default() {
                    holds(Capability::UiModify)
                        .err()
                        .filter(|_| holds(Capability::MessagesIntercept).is_err())
                } else {
                    [
                        (request.modifies_ui(), Capability::UiModify),
                        (request.unlocks(), Capability::MessagesIntercept),
                    ]
                    .into_iter()
                    .filter(|(asked, _)| *asked)
                    .find_map(|(_, capability)| holds(capability).err())
                };
                if let Some(denial) = denied {
                    return HostReturn::Denied {
                        reason: denial.reason().to_owned(),
                    };
                }
                if request == call::PickerOptions::default() {
                    return self.ask_pref(plugin, icebreak_plugins_ui::prefs::Pref::Picker(None));
                }
                match super::super::session_more::picker_options(request) {
                    Ok(options) => self.ask_pref(
                        plugin,
                        icebreak_plugins_ui::prefs::Pref::Picker(Some(options)),
                    ),
                    Err(message) => HostReturn::Error { message },
                }
            }
            call::method::UI_MEDIA_OPTIONS => {
                if let Err(denial) =
                    icebreak_plugins_store::permissions::check(permissions, Capability::UiModify)
                {
                    return HostReturn::Denied {
                        reason: denial.reason().to_owned(),
                    };
                }
                match call.parse::<call::MediaOptions>() {
                    Ok(request) if request == call::MediaOptions::default() => {
                        self.ask_pref(plugin, icebreak_plugins_ui::prefs::Pref::Media(None))
                    }
                    Ok(request) => match super::super::session_more::media_options(request) {
                        Ok(options) => self.ask_pref(
                            plugin,
                            icebreak_plugins_ui::prefs::Pref::Media(Some(options)),
                        ),
                        Err(message) => HostReturn::Error { message },
                    },
                    Err(error) => wrong_payload(method, error),
                }
            }
            call::method::VOICE_HIDE_VIDEO => {
                if let Err(denial) = icebreak_plugins_store::permissions::check(
                    permissions,
                    Capability::VoiceControl,
                ) {
                    return HostReturn::Denied {
                        reason: denial.reason().to_owned(),
                    };
                }
                match call.parse::<call::VoiceHideVideo>() {
                    Ok(request) => match super::super::session_more::hidden_video(request) {
                        Ok(hidden) => self
                            .ask_pref(plugin, icebreak_plugins_ui::prefs::Pref::HideVideo(hidden)),
                        Err(message) => HostReturn::Error { message },
                    },
                    Err(error) => wrong_payload(method, error),
                }
            }
            call::method::UI_TIME_OPTIONS => {
                if let Err(denial) =
                    icebreak_plugins_store::permissions::check(permissions, Capability::UiModify)
                {
                    return HostReturn::Denied {
                        reason: denial.reason().to_owned(),
                    };
                }
                match call.parse::<call::TimeOptions>() {
                    Ok(request) => match super::super::session_more::time_options(request) {
                        Ok(options) => {
                            self.ask_pref(plugin, icebreak_plugins_ui::prefs::Pref::Time(options))
                        }
                        Err(message) => HostReturn::Error { message },
                    },
                    Err(error) => wrong_payload(method, error),
                }
            }
            call::method::MESSAGES_REVEAL_SPOILERS => match call.parse::<call::RevealSpoilers>() {
                Ok(request) => self.ask_pref(
                    plugin,
                    icebreak_plugins_ui::prefs::Pref::Reveal {
                        room: request.room,
                        message: request.message,
                    },
                ),
                Err(error) => wrong_payload(method, error),
            },
            call::method::UI_SET_SUGGESTIONS => match call.parse::<call::SetSuggestions>() {
                Ok(request) => match super::super::session_more::suggestions(request) {
                    Ok(items) => {
                        self.ask_pref(plugin, icebreak_plugins_ui::prefs::Pref::Suggestions(items))
                    }
                    Err(message) => HostReturn::Error { message },
                },
                Err(error) => wrong_payload(method, error),
            },
            call::method::IDENTITY_REFRESH => {
                let person = call
                    .payload
                    .get("person")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned);
                shared.announce(Notice::IdentityRefresh {
                    plugin: plugin.clone(),
                    person,
                });
                HostReturn::Ok(serde_json::Value::Bool(true))
            }
            _ => HostReturn::Unsupported,
        }
    }
}
