//! Voice's settings and the keybinds in `layout.json`, under the keys the
//! iced window writes: what calls send and play, which the core is told of
//! as the window opens ([`VoicePrefs::apply`]), and the keys watched for
//! push to talk and the Keybinds page's toggles.

use std::collections::{BTreeMap, BTreeSet};

use icebreak_core::{
    keybinds::{Action, Binding, Shortcut, TALK_SHORTCUT, Watched},
    noise, push_to_talk, voice_modules, volume,
};
use serde::Deserialize;
use serde_json::{Map, Value};

/// How calls decide when to send the microphone, as Discord's Input Mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InputMode {
    #[default]
    VoiceActivity,
    PushToTalk,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct VoicePrefs {
    /// Your voice is evened out in calls; on unless turned off.
    pub level_voice: Option<bool>,
    pub noise_suppression: noise::Suppressor,
    pub noise_strength: noise::Strength,
    pub reduce_room_echo: bool,
    pub windows_microphone_effects: bool,
    pub voice_modules: voice_modules::Modules,
    pub discord_voice_qos: bool,
    /// The quietest speech Discord calls send, in dBFS.
    pub input_sensitivity: Option<i32>,
    pub input_mode: InputMode,
    pub push_to_talk_key: Option<Shortcut>,
    pub push_to_talk_release_delay: Option<u32>,
    /// The sliders' percentages, 100% unless changed.
    pub microphone_volume: Option<u16>,
    pub speaker_volume: Option<u16>,
    pub volumes: BTreeMap<String, f32>,
    pub stream_volumes: BTreeMap<String, f32>,
    pub muted_people: BTreeSet<String>,
    pub muted_streams: BTreeSet<String>,
    pub soundboard_muted_people: BTreeSet<String>,
    pub gpu_encoding: Option<bool>,
    pub enhanced_live_preview: bool,
    pub hide_share_cursor: bool,
    /// The Keybinds page's keybinds.
    pub keybinds: Vec<Binding>,
}

impl VoicePrefs {
    /// Read from the top of `layout.json`, where iced flattens them; a value
    /// that doesn't read leaves them all at their defaults, as iced does.
    pub fn read(raw: &Map<String, Value>) -> Self {
        let mut prefs = Self::default();
        let field = |key: &str| raw.get(key).filter(|value| !value.is_null());
        // Each on its own, so one bad value doesn't lose the rest.
        macro_rules! read {
            ($($name:ident),* $(,)?) => {$(
                if let Some(value) = field(stringify!($name))
                    && let Ok(read) = Deserialize::deserialize(value)
                {
                    prefs.$name = read;
                }
            )*};
        }
        read!(
            level_voice,
            noise_suppression,
            noise_strength,
            reduce_room_echo,
            windows_microphone_effects,
            voice_modules,
            discord_voice_qos,
            input_sensitivity,
            input_mode,
            push_to_talk_key,
            push_to_talk_release_delay,
            microphone_volume,
            speaker_volume,
            volumes,
            stream_volumes,
            muted_people,
            muted_streams,
            soundboard_muted_people,
            gpu_encoding,
            enhanced_live_preview,
            hide_share_cursor,
            keybinds,
        );
        prefs
    }

    pub fn push_to_talk(&self) -> bool {
        self.input_mode == InputMode::PushToTalk
    }

    /// Tells the core how calls send and play, as the iced window does
    /// as it opens.
    pub fn apply(&self) {
        icebreak_core::leveling::set_enabled(self.level_voice.unwrap_or(true));
        noise::set(self.noise_suppression);
        noise::set_strength(self.noise_strength);
        noise::set_dereverb(self.reduce_room_echo);
        icebreak_core::set_windows_effects(self.windows_microphone_effects);
        voice_modules::set(self.voice_modules);
        icebreak_core::discord_network::set_voice_priority(self.discord_voice_qos);
        let sensitivity = self
            .input_sensitivity
            .unwrap_or(noise::DEFAULT_SENSITIVITY as i32)
            .clamp(-80, 0);
        noise::set_sensitivity(sensitivity as f32);
        push_to_talk::set_on(self.push_to_talk());
        push_to_talk::set_release_delay(
            self.push_to_talk_release_delay
                .unwrap_or(push_to_talk::DEFAULT_RELEASE_DELAY)
                .min(push_to_talk::MOST_RELEASE_DELAY),
        );
        let gain = |value: Option<u16>| {
            volume::from_slider(f32::from(value.unwrap_or(100).min(volume::MAX_PERCENT)))
        };
        volume::set_microphone(gain(self.microphone_volume));
        volume::set_speakers(gain(self.speaker_volume));
        for (person, gain) in &self.volumes {
            volume::set(volume::Kind::Voice, person, *gain);
        }
        for (person, gain) in &self.stream_volumes {
            volume::set(volume::Kind::Stream, person, *gain);
        }
        for person in &self.muted_people {
            volume::mute(volume::Kind::Voice, person, true);
        }
        for person in &self.muted_streams {
            volume::mute(volume::Kind::Stream, person, true);
        }
        for person in &self.soundboard_muted_people {
            volume::mute_soundboard(person, true);
        }
        icebreak_core::stream_worker::set_hardware_encoding(self.gpu_encoding.unwrap_or(true));
        icebreak_core::stream_worker::set_enhanced_preview(self.enhanced_live_preview);
        icebreak_core::stream_worker::set_hide_cursor(self.hide_share_cursor);
    }

    /// The keybinds to watch: push to talk's key, and push to talk
    /// keybinds, only in push to talk; none unassigned, without keys, or a
    /// plugin's (plugins aren't in the Rune window yet).
    pub fn watched(&self) -> Vec<Watched> {
        let talking = self.push_to_talk();
        let talk = self
            .push_to_talk_key
            .iter()
            .filter(|_| talking)
            .map(|keys| Watched {
                id: TALK_SHORTCUT.to_owned(),
                action: Action::PushToTalk,
                keys: keys.clone(),
            });
        let others = self
            .keybinds
            .iter()
            .filter(|binding| binding.enabled)
            .filter_map(|binding| {
                let keys = binding.keys.clone()?;
                match binding.action {
                    Action::Unassigned | Action::PluginBinding(_) | Action::Plugin => None,
                    Action::PushToTalk if !talking => None,
                    action => Some(Watched {
                        id: binding.shortcut_id(),
                        action,
                        keys,
                    }),
                }
            });
        talk.chain(others).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_to_talk_is_watched_only_in_push_to_talk() {
        let raw = serde_json::json!({
            "input_mode": "push_to_talk",
            "push_to_talk_key": {"scancode": 47, "name": "V", "trigger": "v"},
            "keybinds": [
                {"id": 1, "action": "toggle_mute", "keys": {"scancode": 50, "name": "M"}},
                {"id": 2, "action": "toggle_deafen", "enabled": false,
                 "keys": {"scancode": 32, "name": "D"}},
                {"id": 3, "action": "toggle_mute"}
            ],
            "speaker_volume": "loud"
        });
        let Value::Object(raw) = raw else {
            unreachable!()
        };
        let mut prefs = VoicePrefs::read(&raw);
        assert_eq!(prefs.speaker_volume, None, "a bad value is let go alone");
        let actions: Vec<Action> = prefs.watched().iter().map(|w| w.action).collect();
        assert_eq!(actions, [Action::PushToTalk, Action::ToggleMute]);
        prefs.input_mode = InputMode::VoiceActivity;
        let actions: Vec<Action> = prefs.watched().iter().map(|w| w.action).collect();
        assert_eq!(actions, [Action::ToggleMute]);
    }
}
