//! What a plugin asks the application to do, and how the answer is shaped.
//!
//! A guest's host call is one JSON request; the ones only the application can
//! carry out reach it as [`super::News::Notice`]`(Notice::Call)`, and this is
//! where each is done. Everything here is gated on the call's capability and
//! grant before it touches anything, and nothing here waits on a plugin: the
//! answer goes back through the bridge under the guest's own call id.

use super::*;
use icebreak_app_state::state::plugins::calls::PLUGIN_FILE_LIMIT;
use icebreak_app_state::state::plugins::calls::message_item;

mod actions;
mod chat;
mod more;
mod places;

pub use actions::PluginsCallsActions;
trait PluginsCallsHelpers {
    /// `voice.settings`: the microphone and speakers chosen and listed, their
    /// volumes as the page's sliders show them, and the noise suppressor.
    fn plugin_voice_settings(&self) -> serde_json::Value;
    /// `voice.set`: a device picked as the person picks one, and the volumes
    /// and the suppressor handed to the window, which keeps them as its page
    /// does and plays them.
    fn plugin_voice_set(
        &mut self,
        set: icebreak_plugin_api::call::VoiceSet,
    ) -> (Vec<AppEffect>, HostReturn);
    /// The answer to a plugin's `audio.play`: on a sound that plays, whose it
    /// is shows while it plays, so a noise from nowhere always has a name.
    fn plugin_played(
        &mut self,
        plugin: &icebreak_plugin_api::PluginId,
        played: anyhow::Result<()>,
    ) -> (Vec<AppEffect>, icebreak_plugin_api::call::HostReturn);
}

impl PluginsCallsHelpers for Application {
    fn plugin_voice_settings(&self) -> serde_json::Value {
        use icebreak_plugin_api::call::{VoiceDevice, VoiceSettings};
        let voice = &self.state.voice;
        let devices = |list: &[icebreak_app_state::voice::Device]| {
            list.iter()
                .map(|device| VoiceDevice {
                    id: device.id.clone(),
                    name: device.name.clone(),
                })
                .collect()
        };
        let slider = |gain: f32| {
            icebreak_app_state::volume::to_slider(gain)
                .round()
                .clamp(0.0, 200.0) as u8
        };
        let settings = VoiceSettings {
            input_volume: slider(icebreak_app_state::volume::microphone()),
            output_volume: slider(icebreak_app_state::volume::speakers()),
            microphone: voice.microphone.clone(),
            speaker: voice.speaker.clone(),
            microphones: devices(&voice.microphones),
            speakers: devices(&voice.speakers),
            noise_suppression: suppressor_name(icebreak_app_state::noise::chosen()).to_owned(),
        };
        serde_json::to_value(settings).unwrap_or_default()
    }

    fn plugin_voice_set(
        &mut self,
        set: icebreak_plugin_api::call::VoiceSet,
    ) -> (Vec<AppEffect>, HostReturn) {
        let listed = |list: &[icebreak_app_state::voice::Device], id: &str| {
            list.iter().any(|device| device.id == id)
        };
        if let Some(id) = &set.microphone
            && !listed(&self.state.voice.microphones, id)
        {
            return (
                Vec::new(),
                HostReturn::Error {
                    message: format!("no microphone has the id {id}"),
                },
            );
        }
        if let Some(id) = &set.speaker
            && !listed(&self.state.voice.speakers, id)
        {
            return (
                Vec::new(),
                HostReturn::Error {
                    message: format!("no speaker has the id {id}"),
                },
            );
        }
        let mut effects = Vec::new();
        // Mute and deafen as the call bar's buttons do, sounds included; the
        // deafen last, so `{ muted: false, deafened: true }` ends deafened.
        if let Some(muted) = set.muted {
            effects.extend(self.dispatch(AppAction::Voice(
                icebreak_app_state::voice::Command::Mute(muted),
            )));
        }
        if let Some(deafened) = set.deafened {
            effects.extend(self.dispatch(AppAction::Voice(
                icebreak_app_state::voice::Command::Deafen(deafened),
            )));
        }
        if let Some(id) = set.microphone {
            effects.extend(self.dispatch(AppAction::Voice(
                icebreak_app_state::voice::Command::Microphone(id),
            )));
        }
        if let Some(id) = set.speaker {
            effects.extend(self.dispatch(AppAction::Voice(
                icebreak_app_state::voice::Command::Speaker(id),
            )));
        }
        let suppressor = set.noise_suppression.as_deref().map(|name| match name {
            "rnnoise" => icebreak_app_state::noise::Suppressor::RNNoise,
            "off" => icebreak_app_state::noise::Suppressor::Off,
            _ => icebreak_app_state::noise::Suppressor::DeepFilterNet,
        });
        if set.input_volume.is_some() || set.output_volume.is_some() || suppressor.is_some() {
            effects.push(AppEffect::Plugin(Effect::VoiceSettings(VoiceChange {
                input_volume: set.input_volume,
                output_volume: set.output_volume,
                suppressor,
            })));
        }
        (effects, HostReturn::Ok(serde_json::Value::Bool(true)))
    }
    fn plugin_played(
        &mut self,
        plugin: &icebreak_plugin_api::PluginId,
        played: anyhow::Result<()>,
    ) -> (Vec<AppEffect>, icebreak_plugin_api::call::HostReturn) {
        use icebreak_plugin_api::call::HostReturn;
        match played {
            Ok(()) => {
                self.state.plugin_playing = Some(PlayingShown {
                    plugin: plugin.clone(),
                    name: self.plugin_name(plugin),
                    at: icebreak_app_state::clock::now_ms(),
                });
                (
                    vec![AppEffect::Plugin(Effect::Slots)],
                    HostReturn::Ok(serde_json::Value::Bool(true)),
                )
            }
            Err(error) => {
                // A sound that won't play says so in the log, with whose it
                // was and why.
                tracing::warn!(
                    %plugin,
                    why = format!("{error:#}"),
                    "a plugin's sound was refused"
                );
                (
                    Vec::new(),
                    HostReturn::Error {
                        message: format!("{error:#}"),
                    },
                )
            }
        }
    }
}

/// A call about a message, with its message in the timeline's form.
fn with_items(
    request: icebreak_app_state::plugins::state::AppCall,
) -> icebreak_app_state::plugins::state::AppCall {
    use icebreak_app_state::plugins::state::AppCall;
    match request {
        AppCall::Edit {
            room,
            message,
            body,
        } => AppCall::Edit {
            message: message_item(&room, &message),
            room,
            body,
        },
        AppCall::Delete { room, message } => AppCall::Delete {
            message: message_item(&room, &message),
            room,
        },
        AppCall::React {
            room,
            message,
            emoji,
            add,
        } => AppCall::React {
            message: message_item(&room, &message),
            room,
            emoji,
            add,
        },
        AppCall::JumpTo { room, message } => AppCall::JumpTo {
            message: message_item(&room, &message),
            room,
        },
        AppCall::StartReply { room, message } => AppCall::StartReply {
            message: message_item(&room, &message),
            room,
        },
        AppCall::StartEdit { room, message } => AppCall::StartEdit {
            message: message_item(&room, &message),
            room,
        },
        AppCall::Reactors { room, message } => AppCall::Reactors {
            message: message_item(&room, &message),
            room,
        },
        other => other,
    }
}

/// A noise suppressor by the name `voice.settings` and `voice.set` use.
fn suppressor_name(suppressor: icebreak_app_state::noise::Suppressor) -> &'static str {
    match suppressor {
        icebreak_app_state::noise::Suppressor::DeepFilterNet => "deepfilternet",
        icebreak_app_state::noise::Suppressor::RNNoise => "rnnoise",
        icebreak_app_state::noise::Suppressor::Off => "off",
    }
}
