//! A theme's sounds and icons: `"sounds"` replaces Icebreak's own sounds by
//! name and adds sounds to a closed list of interface events; `"icons"`
//! replaces any of the window's icons by name. Both are files in the theme's
//! folder, checked before anything plays or draws them: a sound is decoded
//! whole, under limits, and an icon is an SVG with nothing in it that runs or
//! reaches outside the file (see [`super::check::check_svg`]).

use std::collections::BTreeMap;

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::package::{COLOURS, EXTRA_COLOURS, Error, parse_colour, relative};

macro_rules! bail {
    ($($arg:tt)*) => { return Err(Error(format!($($arg)*))) };
}

mod read_sounds;

pub use read_sounds::*;

/// Where a theme's sound plays: one of Icebreak's own sounds, which it
/// replaces, or an interface event, which only themes give a sound.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Deserialize, serde::Serialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum SoundSlot {
    Join,
    Leave,
    Mute,
    Unmute,
    Deafen,
    Undeafen,
    Message,
    Mention,
    ViewerJoin,
    ViewerLeave,
    StreamStart,
    StreamStop,
    PttActivate,
    PttDeactivate,
    /// A DM call ringing this account, repeated until answered.
    Ring,
    /// Ringing someone else, repeated until they answer.
    Ringback,
    /// The pointer comes onto a button.
    Hover,
    /// A button is clicked.
    Press,
    /// A context menu opens, and closes.
    MenuOpen,
    MenuClose,
    /// A popup or dialog opens, and closes.
    PopupOpen,
    PopupClose,
    /// A switch turns on, and off.
    ToggleOn,
    ToggleOff,
    /// This account sends a message.
    Send,
    /// This account adds a reaction.
    ReactionAdd,
    /// The theme is applied, or its trial starts.
    ThemeApplied,
}

impl SoundSlot {
    pub const ALL: [Self; 27] = [
        Self::Join,
        Self::Leave,
        Self::Mute,
        Self::Unmute,
        Self::Deafen,
        Self::Undeafen,
        Self::Message,
        Self::Mention,
        Self::ViewerJoin,
        Self::ViewerLeave,
        Self::StreamStart,
        Self::StreamStop,
        Self::PttActivate,
        Self::PttDeactivate,
        Self::Ring,
        Self::Ringback,
        Self::Hover,
        Self::Press,
        Self::MenuOpen,
        Self::MenuClose,
        Self::PopupOpen,
        Self::PopupClose,
        Self::ToggleOn,
        Self::ToggleOff,
        Self::Send,
        Self::ReactionAdd,
        Self::ThemeApplied,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Join => "join",
            Self::Leave => "leave",
            Self::Mute => "mute",
            Self::Unmute => "unmute",
            Self::Deafen => "deafen",
            Self::Undeafen => "undeafen",
            Self::Message => "message",
            Self::Mention => "mention",
            Self::ViewerJoin => "viewer-join",
            Self::ViewerLeave => "viewer-leave",
            Self::StreamStart => "stream-start",
            Self::StreamStop => "stream-stop",
            Self::PttActivate => "ptt-activate",
            Self::PttDeactivate => "ptt-deactivate",
            Self::Ring => "ring",
            Self::Ringback => "ringback",
            Self::Hover => "hover",
            Self::Press => "press",
            Self::MenuOpen => "menu-open",
            Self::MenuClose => "menu-close",
            Self::PopupOpen => "popup-open",
            Self::PopupClose => "popup-close",
            Self::ToggleOn => "toggle-on",
            Self::ToggleOff => "toggle-off",
            Self::Send => "send",
            Self::ReactionAdd => "reaction-add",
            Self::ThemeApplied => "theme-applied",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|slot| slot.name() == name)
    }

    /// The interface's events, which only a theme gives a sound: they play
    /// at the theme's own volume, and only while the window is in front.
    pub fn interface(self) -> bool {
        self.index() >= Self::Hover.index()
    }

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|slot| *slot == self)
            .expect("listed")
    }

    /// The Icebreak sound it replaces, if it's one.
    pub fn app_sound(self) -> Option<icebreak_audio::sounds::Sound> {
        use icebreak_audio::sounds::Sound;
        Some(match self {
            Self::Join => Sound::Join,
            Self::Leave => Sound::Leave,
            Self::Mute => Sound::Mute,
            Self::Unmute => Sound::Unmute,
            Self::Deafen => Sound::Deafen,
            Self::Undeafen => Sound::Undeafen,
            Self::Message => Sound::Message,
            Self::Mention => Sound::Mention,
            Self::ViewerJoin => Sound::ViewerJoin,
            Self::ViewerLeave => Sound::ViewerLeave,
            Self::StreamStart => Sound::StreamStart,
            Self::StreamStop => Sound::StreamStop,
            Self::PttActivate => Sound::PttActivate,
            Self::PttDeactivate => Sound::PttDeactivate,
            _ => return None,
        })
    }

    /// The slot that replaces an Icebreak sound.
    pub fn of_sound(sound: icebreak_audio::sounds::Sound) -> Self {
        Self::ALL
            .into_iter()
            .find(|slot| slot.app_sound() == Some(sound))
            .expect("every sound has a slot")
    }

    /// The longest a sound in this slot may last, in seconds: an interface
    /// event's is a blip, a ring repeats.
    pub fn longest(self) -> f32 {
        match self {
            Self::Ring | Self::Ringback => 6.0,
            _ if self.interface() => 1.5,
            _ => 4.0,
        }
    }
}

/// A slot's sound: one file, or several that take turns at random, at a
/// volume against the others.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundChoice {
    pub files: Vec<PathBuf>,
    /// 0 to 1, where 1 is the file as it is.
    pub volume: f32,
}

/// The most files a slot picks among.
pub const MAX_SOUND_FILES: usize = 8;

/// The kinds of sound file a theme ships, by extension.
pub const SOUND_EXTENSIONS: [&str; 4] = ["wav", "ogg", "opus", "mp3"];

/// The largest sound file.
pub const MAX_SOUND_BYTES: u64 = 1 << 20;

/// What a replaced icon is painted with.
#[derive(Clone, Debug, PartialEq)]
pub enum IconColour {
    /// As the stock icon is where it's drawn: one colour, the place's own.
    Tint,
    /// Its own colours, as the SVG draws them.
    Keep,
    /// One of the theme's colours, by its name.
    Token(&'static str),
    /// One colour, ARGB.
    Colour(u32),
}

/// A replaced icon.
#[derive(Clone, Debug, PartialEq)]
pub struct IconChoice {
    pub file: PathBuf,
    pub colour: IconColour,
}

/// The icons a theme may replace, by their name in `ui/icons/` without
/// `.svg`; the interface checks this list against its own.
pub const ICONS: [&str; 151] = [
    "arrow-left",
    "arrow-right",
    "at-sign",
    "ban",
    "bell",
    "bell-off",
    "bold",
    "bot",
    "brush",
    "calendar",
    "chart-bar",
    "check",
    "chevron-down",
    "chevron-left",
    "chevron-right",
    "chevrons-right",
    "circle-plus",
    "circle-stop",
    "clipboard-paste",
    "clock",
    "code",
    "community",
    "copy",
    "copy-plus",
    "crown",
    "discord",
    "download",
    "ellipsis",
    "external-link",
    "eye",
    "eye-off",
    "eyedropper",
    "file",
    "folder",
    "folder-plus",
    "forward",
    "gamepad",
    "gavel",
    "gem",
    "gif",
    "github",
    "globe",
    "hand",
    "hash",
    "hash-lock",
    "hash-warning",
    "headphone-off",
    "headphones",
    "help-circle",
    "history",
    "id-filled",
    "image",
    "image-lock",
    "image-warning",
    "inbox",
    "italic",
    "keyboard",
    "link",
    "lock",
    "log-out",
    "logo",
    "maximize",
    "megaphone",
    "megaphone-lock",
    "megaphone-warning",
    "message-circle",
    "message-square-text",
    "message-square-text-lock",
    "message-square-text-warning",
    "mic",
    "mic-off",
    "minimize",
    "minus",
    "moon",
    "music",
    "noise-bars",
    "noise-bars-off",
    "palette",
    "pause",
    "pen",
    "pencil",
    "pencil-off",
    "phone",
    "phone-off",
    "pin",
    "pin-off",
    "platform-console",
    "platform-desktop",
    "platform-mobile",
    "platform-vr",
    "platform-web",
    "play",
    "plus",
    "refresh-cw",
    "reply",
    "restore",
    "rules",
    "scissors",
    "screen-share",
    "screen-share-off",
    "scroll-down",
    "scroll-left",
    "scroll-right",
    "scroll-up",
    "search",
    "send-horizontal",
    "settings",
    "shield",
    "shop",
    "signal-high",
    "signal-low",
    "signal-medium",
    "slash",
    "smile",
    "smile-plus",
    "soundboard",
    "sparkles",
    "square",
    "square-pen",
    "stage",
    "stage-lock",
    "star",
    "star-filled",
    "sticker",
    "sticky-note",
    "strikethrough",
    "sun",
    "text-case",
    "text-select",
    "thread",
    "translate",
    "trash-2",
    "trending-up",
    "triangle-alert",
    "trophy",
    "tv",
    "user",
    "user-minus",
    "user-pen",
    "user-plus",
    "user-x",
    "users",
    "verified",
    "video",
    "video-off",
    "volume-2",
    "volume-2-bold",
    "volume-2-lock",
    "volume-2-warning",
    "volume-x",
    "x",
];

/// The icon of that name, as the static name Icebreak knows it by.
pub fn icon_named(name: &str) -> Option<&'static str> {
    ICONS.iter().copied().find(|icon| *icon == name)
}

/// Whether a file is a sound, by its extension.
pub fn is_sound(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            SOUND_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

fn sound_file(value: &Value, place: &str) -> Result<PathBuf, Error> {
    let text = value
        .as_str()
        .ok_or_else(|| Error(format!("\"{place}\" names a sound file in the theme")))?;
    let path = relative(text, place)?;
    if !is_sound(&path) {
        bail!("\"{place}\" names \"{text}\": sounds are .wav, .ogg, .opus or .mp3 files");
    }
    Ok(path)
}

#[cfg(test)]
mod tests;
