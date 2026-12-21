//! Voice & Video's settings as their controls change them: each kept in
//! `layout.toml` under the iced window's key and told to the core at once,
//! as [`crate::voice_prefs::VoicePrefs::apply`] does as the window opens.

use icebreak_audio::{
    leveling,
    noise::{self, Strength, Suppressor},
    push_to_talk,
    voice_modules::{self, Modules},
    volume,
};

use super::Prefs;

impl Prefs {
    /// The microphone's (`input`) or the speakers' volume, in percent.
    pub fn set_device_volume(&mut self, input: bool, percent: u16) {
        let percent = percent.min(volume::MAX_PERCENT);
        let gain = volume::from_slider(f32::from(percent));
        if input {
            self.voice.microphone_volume = Some(percent);
            volume::set_microphone(gain);
            self.set_value("microphone_volume", &percent);
        } else {
            self.voice.speaker_volume = Some(percent);
            volume::set_speakers(gain);
            self.set_value("speaker_volume", &percent);
        }
    }

    pub fn set_level_voice(&mut self, on: bool) {
        self.voice.level_voice = Some(on);
        leveling::set_enabled(on);
        self.set_bool("level_voice", on);
    }

    pub fn set_room_echo(&mut self, on: bool) {
        self.voice.reduce_room_echo = on;
        noise::set_dereverb(on);
        self.set_bool("reduce_room_echo", on);
    }

    pub fn set_voice_qos(&mut self, on: bool) {
        self.voice.discord_voice_qos = on;
        icebreak_discord_text::discord_network::set_voice_priority(on);
        self.set_bool("discord_voice_qos", on);
    }

    pub fn set_windows_effects(&mut self, on: bool) {
        self.voice.windows_microphone_effects = on;
        icebreak_audio::audio_io::set_windows_effects(on);
        self.set_bool("windows_microphone_effects", on);
    }

    pub fn set_suppressor(&mut self, suppressor: Suppressor) {
        self.voice.noise_suppression = suppressor;
        noise::set(suppressor);
        self.set_value("noise_suppression", &suppressor);
    }

    pub fn set_noise_strength(&mut self, strength: Strength) {
        self.voice.noise_strength = strength;
        noise::set_strength(strength);
        self.set_value("noise_strength", &strength);
    }

    /// The gate's threshold, in dBFS from -80 to 0.
    pub fn set_sensitivity(&mut self, decibels: i32) {
        let decibels = decibels.clamp(-80, 0);
        self.voice.input_sensitivity = Some(decibels);
        noise::set_sensitivity(decibels as f32);
        self.set_value("input_sensitivity", &decibels);
    }

    pub fn set_talk_delay(&mut self, delay: u32) {
        let delay = delay.min(push_to_talk::MOST_RELEASE_DELAY);
        self.voice.push_to_talk_release_delay = Some(delay);
        push_to_talk::set_release_delay(delay);
        self.set_value("push_to_talk_release_delay", &delay);
    }

    /// How Discord calls send the microphone: raw, stereo, the bitrate
    /// and the boost. A raw microphone on Windows lets Windows' effects
    /// run, which Equalizer APO and the like need.
    pub fn change_modules(&mut self, change: impl FnOnce(&mut Modules)) {
        let was_raw = self.voice.voice_modules.raw;
        change(&mut self.voice.voice_modules);
        let modules = self.voice.voice_modules;
        voice_modules::set(modules);
        self.set_value("voice_modules", &modules);
        if cfg!(windows) && modules.raw && !was_raw && !self.voice.windows_microphone_effects {
            self.set_windows_effects(true);
        }
    }

    pub fn set_gpu_encoding(&mut self, on: bool) {
        self.voice.gpu_encoding = Some(on);
        icebreak_core::stream_worker::set_hardware_encoding(on);
        self.set_bool("gpu_encoding", on);
    }

    pub fn set_live_preview(&mut self, on: bool) {
        self.voice.enhanced_live_preview = on;
        icebreak_core::stream_worker::set_enhanced_preview(on);
        self.set_bool("enhanced_live_preview", on);
    }

    pub fn set_hide_share_cursor(&mut self, on: bool) {
        self.voice.hide_share_cursor = on;
        icebreak_core::stream_worker::set_hide_cursor(on);
        self.set_bool("hide_share_cursor", on);
    }
}
