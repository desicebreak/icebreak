//! The calls about sound, files, recordings, voice and what another place answers.

use super::*;
use icebreak_app_state::plugins::state::AppCall;

pub(super) trait PluginsCallsMore {
    /// The calls about sound, files, recordings, voice and what another place answers.
    fn plugins_call_more(
        &mut self,
        plugin: &icebreak_plugin_api::PluginId,
        request: AppCall,
        done: HostReturn,
    ) -> (Vec<AppEffect>, HostReturn);
}

impl PluginsCallsMore for Application {
    fn plugins_call_more(
        &mut self,
        plugin: &icebreak_plugin_api::PluginId,
        request: AppCall,
        done: HostReturn,
    ) -> (Vec<AppEffect>, HostReturn) {
        match request {
            AppCall::LoadSound { sound } => {
                match icebreak_app_state::plugins::audio::load(plugin.as_str(), &sound) {
                    Ok(loaded) => (
                        Vec::new(),
                        HostReturn::Ok(serde_json::json!({
                            "sound": loaded.sound,
                            "duration_ms": loaded.duration_ms,
                        })),
                    ),
                    Err(error) => (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!("{error:#}"),
                        },
                    ),
                }
            }
            AppCall::PlaySound { sound, volume } => self.plugin_played(
                plugin,
                icebreak_app_state::plugins::audio::play(plugin.as_str(), &sound, volume),
            ),
            AppCall::PlayLoaded { sound, volume } => self.plugin_played(
                plugin,
                icebreak_app_state::plugins::audio::play_loaded(plugin.as_str(), &sound, volume),
            ),
            // Answered when the dialog closes, by `plugins_save_file`; a call
            // that reaches here wasn't routed there.
            AppCall::SaveFile { .. } => (
                Vec::new(),
                HostReturn::Error {
                    message: "a save is answered by the dialog it opens".to_owned(),
                },
            ),
            AppCall::OpenFile(_) => (
                Vec::new(),
                HostReturn::Error {
                    message: "a file is answered by the dialog it opens".to_owned(),
                },
            ),
            AppCall::Drafts => (Vec::new(), self.plugins_drafts()),
            // Answered once Discord or Spotify has, by `plugins_ask`; a call
            // that reaches here wasn't routed there.
            AppCall::RecordStop => match &self.plugin_recorder {
                Some(recording) if recording.plugin == *plugin => {
                    recording.stop_for_plugin();
                    (Vec::new(), done)
                }
                _ => (
                    Vec::new(),
                    HostReturn::Error {
                        message: "this plugin isn't recording".to_owned(),
                    },
                ),
            },
            AppCall::Record { .. } => (
                Vec::new(),
                HostReturn::Error {
                    message: "a recording is answered when it ends".to_owned(),
                },
            ),
            AppCall::SetPluginActivity { .. }
            | AppCall::SetProfile(_)
            | AppCall::Search(_)
            | AppCall::Sessions
            | AppCall::Affinities(_)
            | AppCall::SendVoice { .. }
            | AppCall::Messages { .. }
            | AppCall::Badges { .. }
            | AppCall::MediaFetch { .. }
            | AppCall::ServerDetails { .. }
            | AppCall::FavouriteGifs
            | AppCall::Servers
            | AppCall::Profile { .. }
            | AppCall::Relations { .. }
            | AppCall::Invite { .. }
            | AppCall::Arrange(_)
            | AppCall::Moderate(_)
            | AppCall::Spotify(_) => (
                Vec::new(),
                HostReturn::Error {
                    message: "this call is answered by Discord, later".to_owned(),
                },
            ),
            AppCall::More(call) => self.plugins_more_call(plugin, call),
            AppCall::VoiceSettings => (Vec::new(), HostReturn::Ok(self.plugin_voice_settings())),
            AppCall::VoiceSet(set) => self.plugin_voice_set(set),
            // As a click on a voice channel's row, or a DM's call button: in
            // another call already, the person is asked to switch, as they
            // are for their own click.
            AppCall::VoiceJoin { room, video } => {
                if !self.state.can_join_voice(&room) {
                    return (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!(
                                "{room} has no call this account can join now: it isn't a \
                                 voice channel or a DM with calls, it's locked, or Discord \
                                 isn't connected"
                            ),
                        },
                    );
                }
                let effects = if video {
                    self.request_video_call(room)
                } else {
                    self.request_join_voice(room)
                };
                (effects, done)
            }
            // As a click on the invite's link: the server for a member, else
            // Join a Server showing it.
            AppCall::OpenInvite { code } => match super::account::invite_code(&code) {
                Some(code) if self.state.discord().online => (self.open_invite_link(code), done),
                Some(_) => (
                    Vec::new(),
                    HostReturn::Error {
                        message: "Discord isn't connected".to_owned(),
                    },
                ),
                None => (
                    Vec::new(),
                    HostReturn::Error {
                        message: format!("`{code}` isn't an invite's code or link"),
                    },
                ),
            },
            AppCall::Folders => (
                Vec::new(),
                match serde_json::to_value(self.plugin_rail_entries()) {
                    Ok(entries) => HostReturn::Ok(entries),
                    Err(error) => HostReturn::Error {
                        message: error.to_string(),
                    },
                },
            ),
            AppCall::VoiceLeave => {
                if !self.state.voice.active() {
                    return (Vec::new(), HostReturn::Ok(serde_json::Value::Bool(false)));
                }
                (
                    self.leave_voice(),
                    HostReturn::Ok(serde_json::Value::Bool(true)),
                )
            }
            AppCall::PlayRecording { path, volume } => {
                let played = match path {
                    Some(path) => icebreak_app_state::plugins::audio::play_recording(&path, volume),
                    None => {
                        icebreak_app_state::plugins::audio::stop_recording_playback();
                        Ok(())
                    }
                };
                match played {
                    Ok(()) => (Vec::new(), done),
                    Err(error) => (
                        Vec::new(),
                        HostReturn::Error {
                            message: format!("{error:#}"),
                        },
                    ),
                }
            }
            AppCall::Speak {
                text,
                voice,
                rate,
                volume,
            } => match icebreak_app_state::plugins::audio::speak(
                &text,
                &icebreak_app_state::plugins::audio::Voice {
                    name: voice,
                    rate,
                    volume,
                },
            ) {
                Ok(()) => (Vec::new(), done),
                Err(error) => (
                    Vec::new(),
                    HostReturn::Error {
                        message: error.to_string(),
                    },
                ),
            },
            _ => unreachable!("`plugins_call` routes only these"),
        }
    }
}
