//! A card's Reset: whether each of its settings is at its default, and
//! putting back those that aren't, as their own controls would. A device,
//! a key, a file or a choice with no default of its own has none.

use crate::keybinds::WindowKeybinds;
use icebreak_audio::{
    noise::{DEFAULT_SENSITIVITY, Strength, Suppressor},
    push_to_talk::DEFAULT_RELEASE_DELAY,
    voice_modules::DEFAULT_KBPS,
};

use super::catalog::{Card, Key, keys};
use icebreak_rune_kit::{mobile::Vibration, window::Window};

/// A switch kept under its `layout.toml` key, with its default, for the
/// settings that need no field of their own.
pub(super) fn plain_flag(w: &Window, key: Key) -> Option<(&'static str, bool)> {
    Some(match key {
        Key::LinkPreviews => ("link_previews", true),
        Key::CompactAvatars => ("display_compact_avatars", false),
        Key::CollapseLong => ("collapse_long", false),
        Key::ExtraFormatting => ("extra_formatting", true),
        Key::CodeLineNumbers => ("code_line_numbers", false),
        Key::BoostGems => ("boost_gems", true),
        Key::ShareTyping => ("share_typing", true),
        Key::PeekChannels => ("peek_channels", false),
        Key::ReactionDigits => ("reaction_digits", false),
        Key::DmSearchSwitcher => ("dm_search_switcher", true),
        Key::FlashTaskbar => ("flash_taskbar", true),
        Key::ClockSeconds => ("clock_seconds", false),
        Key::ReducedMotion | Key::ThemeReduceMotion => ("reduce_motion", false),
        // A phone or tablet follows its own setting until told not to.
        Key::SyncReducedMotion => ("sync_reduced_motion", w.touch()),
        Key::AnimateGifs => ("animate_gifs", true),
        Key::AnimateStickers => ("animate_stickers", true),
        Key::AnimateEmoji => ("animate_emoji", true),
        Key::AnimateOther => ("animate_other_images", true),
        Key::ReadableText => ("readable_text", false),
        Key::ProtectContrast => (icebreak_rune_kit::contrast::KEY, true),
        Key::TextGlow => ("text_glow", true),
        Key::SubmenusSlide => ("submenus_slide", true),
        Key::DockPeople => ("dock_people", false),
        Key::BoostGoal => ("boost_goal", true),
        Key::PlainFolderIcons => ("plain_folder_icons", false),
        Key::ProfileEffects => ("profile_effects", true),
        Key::Decorations => ("decorations", true),
        Key::Nameplates => ("nameplates", true),
        Key::MovingCosmetics => ("moving_cosmetics", true),
        Key::NameStyles => ("name_styles", true),
        Key::NameColours => ("name_colours", true),
        Key::ServerTags => ("server_tags", true),
        Key::ProfileFrames => ("profile_frames", true),
        Key::Badges => ("badges", true),
        Key::ProfileBackgrounds => ("profile_backgrounds", true),
        Key::CardConnections => ("card_connections", false),
        Key::ThemeTransitions => ("theme_transitions", false),
        Key::DiscordBar => ("discord_bar", true),
        Key::MultipleWindows => ("multiple_windows", false),
        _ => return None,
    })
}

/// Whether `key` is at its default, or has none.
pub(super) fn at_default(w: &Window, key: Key) -> bool {
    if let Some((name, default)) = plain_flag(w, key) {
        return w.prefs.flag(name, default) == default;
    }
    let prefs = &w.prefs;
    let voice = &prefs.voice;
    let modules = voice.voice_modules;
    match key {
        Key::MicrophoneVolume => voice.microphone_volume.unwrap_or(100) == 100,
        Key::SpeakerVolume => voice.speaker_volume.unwrap_or(100) == 100,
        Key::InputMode => !voice.push_to_talk(),
        Key::InputSensitivity => voice
            .input_sensitivity
            .is_none_or(|at| at == DEFAULT_SENSITIVITY as i32),
        Key::PushToTalkDelay => voice
            .push_to_talk_release_delay
            .is_none_or(|delay| delay == DEFAULT_RELEASE_DELAY),
        Key::UnmuteOnJoin => prefs.unmute_on_join,
        Key::NoiseSuppression => voice.noise_suppression == Suppressor::default(),
        Key::NoiseStrength => voice.noise_strength == Strength::default(),
        Key::LevelVoice => voice.level_voice.unwrap_or(true),
        Key::RoomEcho => !voice.reduce_room_echo,
        Key::GpuEncoding => voice.gpu_encoding.unwrap_or(true),
        Key::HideShareCursor => !voice.hide_share_cursor,
        Key::RawMicrophone => !modules.raw,
        Key::StereoMicrophone => !modules.stereo,
        Key::Bitrate => modules.bitrate_kbps == DEFAULT_KBPS,
        Key::ConstantBitrate => !modules.constant_bitrate,
        Key::MicrophoneBoost => modules.boost_db == 0.0,
        Key::WindowsEffects => !voice.windows_microphone_effects,
        Key::SoundVolume => prefs.sounds.sound_volume.unwrap_or(100) == 100,
        Key::AdjustEachSound => !prefs.sounds.adjust_each_sound,
        Key::SoundSet => prefs.sounds.sound_set == Default::default(),
        Key::CustomSounds => !prefs.sounds.custom_sound_set,
        Key::ReplyPing => prefs.reply_ping,
        Key::StripTracking => prefs.strip_tracking,
        Key::Notifications => prefs.notifications,
        Key::NotificationText => prefs.notification_text,
        Key::BackgroundConnection => prefs.background_connection,
        Key::TimeFormat => prefs.get::<bool>("twelve_hour_clock").is_none(),
        Key::TextSize => {
            super::accessibility::text_px(w) == icebreak_rune_kit::prefs::applied::DEFAULT_TEXT_SIZE
        }
        Key::Vibration => prefs
            .get::<String>(Vibration::KEY)
            .is_none_or(|v| v == "basic"),
        Key::ScrollSpeed => prefs.get::<u16>("scroll_speed").is_none_or(|s| s == 100),
        Key::ChatDisplay => !prefs.message_display_compact,
        Key::GroupSpacing => prefs.get::<u8>("message_group_spacing").is_none(),
        Key::Animations => prefs
            .get::<String>("animate")
            .is_none_or(|a| a == "focused"),
        Key::CloseToTray => prefs.close_to_tray,
        Key::DeveloperMode => !prefs.developer_mode,
        Key::HiddenChannels => !prefs.show_hidden_channels,
        Key::SyncReads => prefs.sync_discord_reads,
        Key::ShowIdle => prefs.show_idle,
        Key::HideBlocked => !prefs.hide_blocked,
        _ => true,
    }
}

/// Puts `card`'s settings back to their defaults.
pub(super) fn card(w: &mut Window, card: Card) {
    for key in keys(card) {
        if !at_default(w, key) {
            restore(w, key);
        }
    }
}

fn restore(w: &mut Window, key: Key) {
    use icebreak_app_state::Action;
    if let Some((name, _)) = plain_flag(w, key) {
        w.prefs.unset(name);
        return;
    }
    let prefs = &mut w.prefs;
    match key {
        Key::MicrophoneVolume => prefs.set_device_volume(true, 100),
        Key::SpeakerVolume => prefs.set_device_volume(false, 100),
        Key::InputMode => {
            prefs.set_push_to_talk(false);
            w.watch_keybinds();
        }
        Key::InputSensitivity => prefs.set_sensitivity(DEFAULT_SENSITIVITY as i32),
        Key::PushToTalkDelay => prefs.set_talk_delay(DEFAULT_RELEASE_DELAY),
        Key::UnmuteOnJoin => prefs.set_unmute_on_join(true),
        Key::NoiseSuppression => prefs.set_suppressor(Suppressor::default()),
        Key::NoiseStrength => prefs.set_noise_strength(Strength::default()),
        Key::LevelVoice => prefs.set_level_voice(true),
        Key::RoomEcho => prefs.set_room_echo(false),
        Key::GpuEncoding => prefs.set_gpu_encoding(true),
        Key::HideShareCursor => prefs.set_hide_share_cursor(false),
        Key::RawMicrophone => prefs.change_modules(|m| m.raw = false),
        Key::StereoMicrophone => prefs.change_modules(|m| m.stereo = false),
        Key::Bitrate => prefs.change_modules(|m| m.bitrate_kbps = DEFAULT_KBPS),
        Key::ConstantBitrate => prefs.change_modules(|m| m.constant_bitrate = false),
        Key::MicrophoneBoost => prefs.change_modules(|m| m.boost_db = 0.0),
        Key::WindowsEffects => prefs.set_windows_effects(false),
        Key::SoundVolume => prefs.set_sound_volume(100),
        Key::AdjustEachSound => prefs.set_adjust_each_sound(false),
        Key::SoundSet => prefs.set_sound_set(Default::default()),
        Key::CustomSounds => {
            prefs.set_custom_sound_set(false);
            super::apply_rings(w);
        }
        Key::ReplyPing => {
            prefs.set_reply_ping(true);
            w.dispatch(Action::ReplyPing(true));
        }
        Key::StripTracking => {
            prefs.set_strip_tracking(true);
            w.dispatch(Action::StripTracking(true));
        }
        Key::Notifications => prefs.set_notifications(true),
        Key::NotificationText => prefs.set_notification_text(true),
        Key::BackgroundConnection => prefs.set_background_connection(true),
        Key::TimeFormat => prefs.unset("twelve_hour_clock"),
        Key::TextSize => {
            prefs.unset("chat_text_size");
            prefs.unset("text_size");
        }
        Key::Vibration => prefs.unset(Vibration::KEY),
        Key::ScrollSpeed => prefs.unset("scroll_speed"),
        Key::ChatDisplay => prefs.set_compact(false),
        Key::GroupSpacing => prefs.unset("message_group_spacing"),
        Key::Animations => prefs.unset("animate"),
        Key::CloseToTray => prefs.set_close_to_tray(true),
        Key::DeveloperMode => prefs.set_developer_mode(false),
        Key::HiddenChannels => {
            prefs.set_show_hidden_channels(false);
            w.dispatch(Action::ShowHiddenChannels(false));
        }
        Key::SyncReads => {
            prefs.set_sync_discord_reads(true);
            w.dispatch(Action::SyncDiscordReads(true));
        }
        Key::ShowIdle => super::discord::set_show_idle(w, true),
        Key::HideBlocked => {
            prefs.set_hide_blocked(false);
            w.dispatch(Action::HideBlocked(false));
        }
        _ => {}
    }
}
