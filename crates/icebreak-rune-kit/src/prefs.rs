//! Window preferences stored in the data folder's `layout.toml`.
//! Reads and writes the same top-level keys as `icebreak-iced`, leaving any
//! unknown keys untouched so switching between windows preserves everything.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use icebreak_app_state::Action;
use icebreak_audio::sounds::{self, Sound, SoundSet};
use icebreak_core::layout_file::{self, LAYOUT};
use icebreak_protocol::desktop::{IconChoice, IconTarget};
use icebreak_text::i18n::{Language, set_language};
use toml::{Table, Value};

use icebreak_protocol::keybinds::{Action as KeybindAction, Binding, Shortcut};

use crate::voice_prefs::{InputMode, VoicePrefs};

pub mod applied;
mod more;
mod networks;
mod notify;
mod voice_set;

#[derive(Clone, Debug)]
pub struct Prefs {
    root: PathBuf,
    raw: Table,
    pub theme: Option<String>,
    pub interface_language: Option<String>,
    pub message_display_compact: bool,
    pub developer_mode: bool,
    pub hide_blocked: bool,
    /// Messages' link previews and invite cards, on unless turned off.
    pub link_previews: bool,
    pub reply_ping: bool,
    pub strip_tracking: bool,
    pub show_hidden_channels: bool,
    pub sync_discord_reads: bool,
    pub unmute_on_join: bool,
    pub deafen_on_join: bool,
    /// Advanced's software rendering, from the next start: the Rune window
    /// draws on the GPU unless this is on. Its own key, not iced's
    /// `gpu_rendering`, whose default is the CPU.
    pub software_rendering: bool,
    /// Notifications while Icebreak isn't in front, and whether they say
    /// what the message says.
    pub notifications: bool,
    pub notification_text: bool,
    /// A phone keeps the connection in the background, for notifications.
    pub background_connection: bool,
    /// Closing the window leaves Icebreak in the tray, where there is one.
    pub close_to_tray: bool,
    /// Appearance's See-through choices, which decide what the desktop is
    /// asked to draw behind the window (`see_through`).
    pub see_through: crate::see_through::SeeThrough,
    /// Whether the sign-in entry starts Icebreak in the tray (`autostart`).
    #[cfg_attr(not(desktop), allow(dead_code))]
    pub autostart_tray: Option<bool>,
    /// Tell Discord when the user is idle/away.
    pub show_idle: bool,
    /// The desktop icons' artwork, as iced's Appearance keeps it.
    pub application_icon: IconChoice,
    pub tray_icon: Option<IconChoice>,
    pub tray_uses_application_icon: Option<bool>,
    pub sounds: SoundPrefs,
    /// Streamer Mode settings (`layout.toml`'s `streamer_mode`).
    pub streamer: StreamerPrefs,
    /// Voice's settings and the keybinds.
    pub voice: VoicePrefs,
    /// About: looking for releases, nightlies among them, the release
    /// skipped, and the last told of in a notification.
    pub check_for_updates: bool,
    pub update_nightlies: bool,
    pub skipped_update: Option<String>,
    pub announced_update: Option<String>,
    /// Counts the changes kept, so what applies a setting looks when it moves.
    revision: u64,
    /// Cached hot per-row settings kept in sync on load, save, and refresh.
    cached: more::Cached,
    /// `[networks]` as the file had it when Icebreak started: what the
    /// networks were applied with, for a setting that takes a restart.
    networks_at_start: Option<Value>,
}

/// Subset of `layout.toml`'s `streamer_mode` used by the Rune window.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamerPrefs {
    pub on: bool,
    pub while_sharing: bool,
    pub silence_sounds: bool,
    pub silence_notifications: bool,
}

impl Default for StreamerPrefs {
    fn default() -> Self {
        Self {
            on: false,
            while_sharing: true,
            silence_sounds: false,
            silence_notifications: false,
        }
    }
}

impl StreamerPrefs {
    fn read(raw: &Table) -> Self {
        let Some(obj) = raw.get("streamer_mode").and_then(Value::as_table) else {
            return Self::default();
        };
        let flag =
            |key: &str, default: bool| obj.get(key).and_then(Value::as_bool).unwrap_or(default);
        Self {
            on: flag("on", false),
            while_sharing: flag("while_sharing", true),
            silence_sounds: flag("silence_sounds", false),
            silence_notifications: flag("silence_notifications", false),
        }
    }

    pub fn active(&self, sharing: bool) -> bool {
        self.on || (self.while_sharing && sharing)
    }
}

/// How loud Icebreak's sounds play and on what instrument, as Settings →
/// Sounds keeps them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundPrefs {
    pub sound_set: SoundSet,
    pub sound_volume: Option<u8>,
    pub adjust_each_sound: bool,
    pub each_sound: BTreeMap<Sound, u8>,
    pub custom_sound_set: bool,
    pub custom_sound_choices:
        BTreeMap<icebreak_themes::themes::media::SoundSlot, crate::custom_sounds::Choice>,
}

impl SoundPrefs {
    fn read(raw: &Table) -> Self {
        Self {
            sound_set: parsed(raw, "sound_set").unwrap_or_default(),
            sound_volume: parsed(raw, "sound_volume"),
            adjust_each_sound: raw
                .get("adjust_each_sound")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            each_sound: parsed(raw, "each_sound").unwrap_or_default(),
            custom_sound_set: raw
                .get("custom_sound_set")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            custom_sound_choices: parsed(raw, "custom_sound_choices").unwrap_or_default(),
        }
    }

    /// How loud `sound` plays, as a gain.
    pub fn gain(&self, sound: Sound) -> f32 {
        let each = self
            .each_sound
            .get(&sound)
            .copied()
            .filter(|_| self.adjust_each_sound)
            .unwrap_or(100);
        sounds::gain(self.sound_volume.unwrap_or(100)) * sounds::gain(each)
    }

    pub fn custom_choice(
        &self,
        slot: icebreak_themes::themes::media::SoundSlot,
    ) -> crate::custom_sounds::Choice {
        self.custom_sound_choices
            .get(&slot)
            .copied()
            .unwrap_or_default()
    }
}

impl Prefs {
    pub fn load(root: &Path) -> Self {
        let raw = std::fs::read_to_string(root.join(LAYOUT))
            .ok()
            .and_then(|text| toml::from_str::<Table>(&text).ok())
            .unwrap_or_default();

        let string = |key: &str| {
            raw.get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let flag =
            |key: &str, default: bool| raw.get(key).and_then(Value::as_bool).unwrap_or(default);

        let icon = |key: &str| parsed::<IconChoice>(&raw, key);

        let interface_language = string("interface_language");
        if let Some(code) = &interface_language
            && let Some(lang) = Language::from_code(code)
        {
            set_language(lang);
        }

        Self {
            root: root.to_path_buf(),
            theme: string("theme"),
            interface_language,
            message_display_compact: flag("message_display_compact", false),
            developer_mode: flag("developer_mode", false),
            hide_blocked: flag("hide_blocked", false),
            link_previews: flag("link_previews", true),
            reply_ping: flag("reply_ping", true),
            strip_tracking: flag("strip_tracking", true),
            show_hidden_channels: flag("show_hidden_channels", false),
            sync_discord_reads: flag("sync_discord_reads", true),
            unmute_on_join: flag("unmute_on_join", true),
            deafen_on_join: flag("deafen_on_join", false),
            software_rendering: flag("software_rendering", false),
            notifications: flag("notifications", true),
            notification_text: flag("notification_text", true),
            background_connection: flag("background_connection", true),
            close_to_tray: flag("close_to_tray", true),
            see_through: crate::see_through::SeeThrough::read(&raw),
            autostart_tray: raw.get("autostart_tray").and_then(Value::as_bool),
            show_idle: flag("show_idle", true),
            application_icon: icon("application_icon").unwrap_or_default(),
            tray_icon: icon("tray_icon"),
            tray_uses_application_icon: raw
                .get("tray_uses_application_icon")
                .and_then(Value::as_bool),
            sounds: SoundPrefs::read(&raw),
            streamer: StreamerPrefs::read(&raw),
            voice: VoicePrefs::read(&raw),
            check_for_updates: flag("check_for_updates", false),
            update_nightlies: flag("update_nightlies", false),
            skipped_update: string("skipped_update"),
            announced_update: string("announced_update"),
            revision: 0,
            cached: more::Cached::read(&raw),
            networks_at_start: raw.get("networks").cloned(),
            raw,
        }
    }

    /// Actions to inform the core of persisted preferences on startup.
    pub fn startup_actions(&self) -> [Action; 6] {
        [
            Action::HideBlocked(self.hide_blocked),
            Action::ReplyPing(self.reply_ping),
            Action::StripTracking(self.strip_tracking),
            Action::ShowHiddenChannels(self.show_hidden_channels),
            Action::SyncDiscordReads(self.sync_discord_reads),
            Action::ActivityCardsHidden(self.flag("activity_cards_hidden", false)),
        ]
    }

    pub fn set_theme(&mut self, id: &str) {
        self.theme = Some(id.to_owned());
        self.raw
            .insert("theme".into(), Value::String(id.to_owned()));
        self.save();
    }

    pub fn set_language(&mut self, language: Option<Language>) {
        match language {
            Some(lang) => {
                set_language(lang);
                let code = lang.code().to_owned();
                self.interface_language = Some(code.clone());
                self.raw
                    .insert("interface_language".into(), Value::String(code));
            }
            None => {
                set_language(Language::system());
                self.interface_language = None;
                self.raw.remove("interface_language");
            }
        }
        self.save();
    }

    pub fn set_compact(&mut self, on: bool) {
        self.message_display_compact = on;
        self.set_bool("message_display_compact", on);
    }

    pub fn set_developer_mode(&mut self, on: bool) {
        self.developer_mode = on;
        self.set_bool("developer_mode", on);
    }

    /// Whether the friends list's note about blocked accounts was closed for `user`.
    pub fn blocked_notice_closed(&self, user: &str) -> bool {
        self.raw
            .get("blocked_notice_closed")
            .and_then(Value::as_array)
            .is_some_and(|users| users.iter().any(|closed| closed.as_str() == Some(user)))
    }

    pub fn close_blocked_notice(&mut self, user: &str) {
        let mut users = self
            .raw
            .get("blocked_notice_closed")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        users.push(Value::String(user.to_owned()));
        self.raw
            .insert("blocked_notice_closed".into(), Value::Array(users));
        self.save();
    }

    pub fn skip_call_prompt(&self) -> bool {
        self.raw
            .get("skip_call_prompt")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    pub fn set_skip_call_prompt(&mut self, on: bool) {
        self.set_bool("skip_call_prompt", on);
    }

    pub fn set_hide_blocked(&mut self, on: bool) {
        self.hide_blocked = on;
        self.set_bool("hide_blocked", on);
    }

    pub fn set_reply_ping(&mut self, on: bool) {
        self.reply_ping = on;
        self.set_bool("reply_ping", on);
    }

    pub fn set_strip_tracking(&mut self, on: bool) {
        self.strip_tracking = on;
        self.set_bool("strip_tracking", on);
    }

    pub fn set_show_hidden_channels(&mut self, on: bool) {
        self.show_hidden_channels = on;
        self.set_bool("show_hidden_channels", on);
    }

    pub fn set_sync_discord_reads(&mut self, on: bool) {
        self.sync_discord_reads = on;
        self.set_bool("sync_discord_reads", on);
    }

    pub fn set_unmute_on_join(&mut self, on: bool) {
        self.unmute_on_join = on;
        self.set_bool("unmute_on_join", on);
    }

    pub fn set_deafen_on_join(&mut self, on: bool) {
        self.deafen_on_join = on;
        self.set_bool("deafen_on_join", on);
    }

    pub fn set_software_rendering(&mut self, on: bool) {
        self.software_rendering = on;
        self.set_bool("software_rendering", on);
    }

    #[cfg_attr(not(desktop), allow(dead_code))]
    pub fn set_autostart_tray(&mut self, on: bool) {
        self.autostart_tray = Some(on);
        self.set_bool("autostart_tray", on);
    }

    /// Push to talk, or voice activity, as Input Mode or a keybind turns it.
    pub fn set_push_to_talk(&mut self, on: bool) {
        self.voice.input_mode = if on {
            InputMode::PushToTalk
        } else {
            InputMode::VoiceActivity
        };
        icebreak_audio::push_to_talk::set_on(on);
        let mode = if on { "push_to_talk" } else { "voice_activity" };
        self.raw
            .insert("input_mode".into(), Value::String(mode.into()));
        self.save();
    }

    /// Push to talk's keys, or none.
    pub fn set_push_to_talk_key(&mut self, keys: Option<Shortcut>) {
        match &keys {
            Some(keys) => self.set_value("push_to_talk_key", keys),
            None => {
                self.raw.remove("push_to_talk_key");
                self.save();
            }
        }
        self.voice.push_to_talk_key = keys;
    }

    /// Adds a keybind that does nothing yet, as the Keybinds page's Add
    /// does; its id.
    pub fn add_keybind(&mut self) -> u32 {
        let id = self.voice.keybinds.iter().map(|b| b.id).max().unwrap_or(0) + 1;
        self.voice.keybinds.push(Binding {
            id,
            action: KeybindAction::Unassigned,
            enabled: true,
            keys: None,
            plugin: None,
        });
        self.keep_keybinds();
        id
    }

    /// Changes keybind `id`, if there is one, and keeps the keybinds.
    pub fn change_keybind(&mut self, id: u32, change: impl FnOnce(&mut Binding)) {
        if let Some(binding) = self.voice.keybinds.iter_mut().find(|b| b.id == id) {
            change(binding);
            self.keep_keybinds();
        }
    }

    pub fn remove_keybind(&mut self, id: u32) {
        self.voice.keybinds.retain(|binding| binding.id != id);
        self.keep_keybinds();
    }

    fn keep_keybinds(&mut self) {
        let keybinds = std::mem::take(&mut self.voice.keybinds);
        self.set_value("keybinds", &keybinds);
        self.voice.keybinds = keybinds;
    }

    /// A `layout.toml` key's value, as iced's layout wrote it, if it reads.
    pub fn value<T: serde::de::DeserializeOwned>(&self, key: &str) -> Option<T> {
        parsed(&self.raw, key)
    }

    pub fn set_value(&mut self, key: &str, value: &impl serde::Serialize) {
        match Value::try_from(value) {
            Ok(value) => {
                self.raw.insert(key.into(), value);
                self.save();
            }
            Err(error) => tracing::warn!(%error, key, "could not keep a setting"),
        }
    }

    pub fn set_check_for_updates(&mut self, on: bool) {
        self.check_for_updates = on;
        self.set_bool("check_for_updates", on);
    }

    pub fn set_update_nightlies(&mut self, on: bool) {
        self.update_nightlies = on;
        self.set_bool("update_nightlies", on);
    }

    pub fn set_skipped_update(&mut self, tag: &str) {
        self.skipped_update = Some(tag.to_owned());
        self.set_value("skipped_update", &tag);
    }

    pub fn set_announced_update(&mut self, tag: &str) {
        self.announced_update = Some(tag.to_owned());
        self.set_value("announced_update", &tag);
    }

    pub fn set_close_to_tray(&mut self, on: bool) {
        self.close_to_tray = on;
        self.set_bool("close_to_tray", on);
    }

    /// The tray's artwork: the application icon's unless it has its own.
    /// Matching presets share; two Custom choices are separate files.
    pub fn tray_artwork(&self) -> (IconTarget, &IconChoice) {
        let shared = self.tray_uses_application_icon.unwrap_or_else(|| {
            self.tray_icon
                .as_ref()
                .is_none_or(|tray| *tray != IconChoice::Custom && *tray == self.application_icon)
        });
        match &self.tray_icon {
            _ if shared => (IconTarget::Application, &self.application_icon),
            Some(tray) => (IconTarget::Tray, tray),
            None => (IconTarget::Tray, &IconChoice::Default),
        }
    }

    pub fn set_sound_set(&mut self, set: SoundSet) {
        self.sounds.sound_set = set;
        self.set_value("sound_set", &set);
    }

    pub fn set_sound_volume(&mut self, volume: u8) {
        let volume = volume.min(200);
        self.sounds.sound_volume = Some(volume);
        self.set_value("sound_volume", &volume);
    }

    pub fn set_adjust_each_sound(&mut self, on: bool) {
        self.sounds.adjust_each_sound = on;
        self.set_bool("adjust_each_sound", on);
    }

    pub fn set_each_sound(&mut self, sound: Sound, volume: u8) {
        let volume = volume.min(100);
        self.sounds.each_sound.insert(sound, volume);
        let each = self.sounds.each_sound.clone();
        self.set_value("each_sound", &each);
    }

    pub fn set_custom_sound_set(&mut self, on: bool) {
        self.sounds.custom_sound_set = on;
        self.set_bool("custom_sound_set", on);
    }

    pub fn set_custom_sound_choice(
        &mut self,
        slot: icebreak_themes::themes::media::SoundSlot,
        choice: crate::custom_sounds::Choice,
    ) {
        if choice == crate::custom_sounds::Choice::Default {
            self.sounds.custom_sound_choices.remove(&slot);
        } else {
            self.sounds.custom_sound_choices.insert(slot, choice);
        }
        let choices = self.sounds.custom_sound_choices.clone();
        self.set_value("custom_sound_choices", &choices);
    }

    pub fn set_streamer_on(&mut self, on: bool) {
        self.streamer.on = on;
        self.set_streamer_bool("on", on);
    }

    pub fn set_streamer_while_sharing(&mut self, on: bool) {
        self.streamer.while_sharing = on;
        self.set_streamer_bool("while_sharing", on);
    }

    pub fn set_streamer_silence_sounds(&mut self, on: bool) {
        self.streamer.silence_sounds = on;
        self.set_streamer_bool("silence_sounds", on);
    }

    pub fn set_streamer_silence_notifications(&mut self, on: bool) {
        self.streamer.silence_notifications = on;
        self.set_streamer_bool("silence_notifications", on);
    }

    #[cfg(feature = "plugins")]
    pub fn set_input_volume(&mut self, volume: u8) {
        self.set_value("microphone_volume", &volume.min(200));
    }

    #[cfg(feature = "plugins")]
    pub fn set_output_volume(&mut self, volume: u8) {
        self.set_value("speaker_volume", &volume.min(200));
    }

    #[cfg(feature = "plugins")]
    pub fn set_noise_suppression(&mut self, suppressor: icebreak_audio::noise::Suppressor) {
        icebreak_audio::noise::set(suppressor);
        self.set_value("noise_suppression", &suppressor);
    }

    fn set_streamer_bool(&mut self, key: &str, value: bool) {
        let entry = self
            .raw
            .entry("streamer_mode".to_owned())
            .or_insert_with(|| Value::Table(Table::new()));
        if !entry.is_table() {
            *entry = Value::Table(Table::new());
        }
        if let Some(obj) = entry.as_table_mut() {
            obj.insert(key.to_owned(), Value::Boolean(value));
        }
        self.save();
    }

    fn set_bool(&mut self, key: &str, value: bool) {
        self.raw.insert(key.into(), Value::Boolean(value));
        self.save();
    }

    fn save(&mut self) {
        self.revision += 1;
        self.cached = more::Cached::read(&self.raw);
        if let Ok(text) = toml::to_string_pretty(&self.raw)
            && let Err(error) = layout_file::write(&self.root, text.as_bytes())
        {
            tracing::warn!(%error, "could not write layout.toml");
        }
    }
}

/// `key`'s value as iced's layout wrote it, if it reads as one.
fn parsed<T: serde::de::DeserializeOwned>(raw: &Table, key: &str) -> Option<T> {
    raw.get(key)?.clone().try_into().ok()
}
