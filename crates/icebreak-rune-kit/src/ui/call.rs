//! State the window keeps between frames for `view/call/details`, `view/call/popout`, `view/call/popups`, `view/call/popups/person`, `view/call/popups/share`, `view/call/stage_layout`.

use crate::window::Window;
use icebreak_media::stream_worker::{Shareable, Source};
use icebreak_model::voice::Ceiling;
use icebreak_model::voice::Command;
use icebreak_model::voice::LinkStats;
use icebreak_model::voice::PlaybackApp;
use icebreak_model::voice::Resolution;
use icebreak_model::voice::StreamAudio;
use icebreak_model::voice::StreamQuality;
use icebreak_text::i18n;
use icebreak_text::i18n::tr;
use rune::Pixels;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::mpsc::channel;
use std::time::Instant;

/// The card's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Connection,
    Privacy,
    Stream,
}

/// What the details show, while they show.
#[derive(Default)]
pub struct Details {
    pub stats: Option<LinkStats>,
    pub tab: Tab,
    pub copied: Option<Instant>,
}

/// A device menu's row whose choices show beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceList {
    Devices,
    Profiles,
}

/// What opens from a control, above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popup {
    Input,
    Output,
    Share,
    Soundboard,
    SoundboardVolume,
    MoreOptions,
    /// The connection's details, from the signal.
    Link,
    /// Where a phone's call is heard.
    Route,
}

impl Popup {
    /// The control the popup opens above.
    pub fn anchor(self) -> &'static str {
        match self {
            Popup::Input => "account/mic-options",
            Popup::Output => "account/headphones-options",
            Popup::Share => SHARE_CONTROL,
            Popup::Soundboard | Popup::SoundboardVolume => "voice/soundboard",
            Popup::MoreOptions => "stage/more",
            Popup::Link => "voice/status",
            Popup::Route => "stage/route",
        }
    }

    pub fn width(self) -> f32 {
        match self {
            Popup::Input | Popup::Output | Popup::SoundboardVolume => DEVICE_WIDTH,
            Popup::Share => SHARE_WIDTH,
            Popup::Soundboard => SOUNDBOARD_WIDTH,
            Popup::MoreOptions | Popup::Route => 290.0,
            Popup::Link => DETAILS_WIDTH,
        }
    }
}

/// Whose volumes someone's menu in a call shows.
#[derive(Clone, Debug)]
pub struct Menu {
    pub person: String,
    pub name: String,
    pub streaming: bool,
    /// The slider being dragged, by its kind, and where it is.
    pub drafts: [Option<u32>; 2],
}

/// A setting of the stream whose row opens its choices beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Audio,
    Resolution,
    FrameRate,
    Bitrate,
}

/// A source's picture, once taken, and the size of the source.
pub struct SourcePreview {
    pub pixels: Pixels,
    pub width: u32,
    pub height: u32,
}

/// What's listed to share, as it comes from the thread that lists it.
#[derive(Default)]
pub struct Listing {
    pub sources: Vec<Shareable>,
    pub playback: Vec<Arc<PlaybackApp>>,
}

/// The dock's share button.
pub const SHARE_CONTROL: &str = "voice/share";

/// Lists what can be shared, for the menu above the control `above`, which
/// shows once it's all in.
pub fn open_share(w: &mut Window, above: &'static str) {
    let share = Share::open(w);
    super::frame_rate::start(w, share.quality.fps);
    let calls = &mut w.areas.calls;
    calls.share = Some(share);
    calls.popup_above = Some(above);
    calls.popup = Some(Popup::Share);
}

/// The share menu's sources and choices; while it lists them, only the
/// receiver of that listing.
pub struct Share {
    pub listing: Option<Receiver<Listing>>,
    pub pictures: Option<Receiver<(Source, SourcePreview)>>,
    pub screens: Vec<(String, Option<SourcePreview>)>,
    pub windows: Vec<(String, Option<SourcePreview>)>,
    pub cameras: Vec<String>,
    /// Every source in the menu's order (screens, windows, the system's
    /// dialog, cameras).
    pub sources: Vec<Source>,
    /// The system's dialog picks a screen or window.
    pub dialog: bool,
    pub pick: Option<usize>,
    pub quality: StreamQuality,
    /// It switches what's shared, at the stream's quality.
    pub switching: bool,
    pub preview_stop: Arc<AtomicBool>,
    pub audio: StreamAudio,
    pub audio_options: Vec<(StreamAudio, String)>,
    /// The setting whose choices show beside its row.
    pub side: Option<Setting>,
    /// The one the pointer asks for in its place.
    pub pending: crate::submenu::Pending<Setting>,
}

impl Drop for Share {
    fn drop(&mut self) {
        self.preview_stop.store(true, Ordering::Relaxed);
    }
}

impl Share {
    /// The menu, while it lists what can be shared on a thread of its own.
    pub fn open(w: &Window) -> Self {
        let (sender, receiver) = channel();
        std::thread::spawn(move || {
            let sources = icebreak_media::stream_worker::shareable();
            let playback = icebreak_audio::stream_audio::playback_apps()
                .into_iter()
                .map(Arc::new)
                .collect();
            sender.send(Listing { sources, playback }).ok();
        });
        let voice = &w.client.state().voice;
        Self {
            listing: Some(receiver),
            pictures: None,
            screens: vec![],
            windows: vec![],
            cameras: vec![],
            sources: vec![],
            dialog: false,
            pick: None,
            quality: voice.quality,
            switching: voice.sharing.is_some(),
            preview_stop: Arc::new(AtomicBool::new(false)),
            audio: voice.stream_audio.clone(),
            audio_options: vec![],
            side: None,
            pending: Default::default(),
        }
    }

    pub fn listed(&self) -> bool {
        self.listing.is_none()
    }

    pub fn dimensions(&self) -> Option<(u32, u32)> {
        let preview = self.screens.get(self.pick?)?.1.as_ref()?;
        Some((preview.width, preview.height))
    }

    pub fn supports(&self, resolution: Resolution) -> bool {
        resolution.suits(self.dimensions())
    }

    pub fn resolution(&self) -> Resolution {
        if self.supports(self.quality.resolution) {
            self.quality.resolution
        } else {
            Resolution::Source
        }
    }

    pub fn resolution_label(&self, resolution: Resolution) -> String {
        if resolution == Resolution::Source
            && let Some((width, height)) = self.dimensions()
        {
            let (fitted, _) = Resolution::fit(width, height, resolution.bounds());
            let cap = if fitted + 1 < width {
                tr(" (up to 4K)")
            } else {
                ""
            };
            return format!("{} · {width} × {height}{cap}", tr("Source"));
        }
        RESOLUTIONS
            .iter()
            .find(|(preset, _)| *preset == resolution)
            .map_or("", |(_, label)| tr(label))
            .to_owned()
    }

    pub fn go_live(&self) -> Command {
        Command::GoLive {
            quality: self.quality,
            effective_resolution: self.resolution(),
        }
    }

    /// The settings with a row, in the rows' order: a stream that's live
    /// keeps its quality, so only its audio changes.
    pub fn settings(&self) -> &'static [Setting] {
        if self.switching {
            &[Setting::Audio]
        } else {
            &[
                Setting::Audio,
                Setting::Resolution,
                Setting::FrameRate,
                Setting::Bitrate,
            ]
        }
    }

    /// What `setting` is set to, as its row names it.
    pub fn value(&self, setting: Setting) -> String {
        match setting {
            Setting::Audio => self
                .audio_options
                .iter()
                .find(|(audio, _)| *audio == self.audio)
                .map_or_else(String::new, |(_, title)| title.clone()),
            Setting::Resolution => self.resolution_label(self.resolution()),
            Setting::FrameRate => i18n::fill(tr("{} fps"), &[&self.quality.fps]),
            Setting::Bitrate => tr(ceiling(self.quality.ceiling).0).to_owned(),
        }
    }
}

/// How the share menu names a choice of bitrate, and what it says under it.
pub fn ceiling(ceiling: Ceiling) -> (&'static str, &'static str) {
    match ceiling {
        Ceiling::Lean => (i18n::later("Lean"), i18n::later("For a slow connection")),
        Ceiling::Balanced => (i18n::later("Balanced"), i18n::later("For most sharing")),
        Ceiling::Sharp => (
            i18n::later("Sharp"),
            i18n::later("For motion, using more of the connection"),
        ),
    }
}

pub const RESOLUTIONS: [(Resolution, &str); 5] = [
    (Resolution::P480, "480p"),
    (Resolution::P720, "720p"),
    (Resolution::P1080, "1080p"),
    (Resolution::P1440, "1440p"),
    (Resolution::Source, i18n::later("Source")),
];

/// The tile shown large.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Focus {
    Person(String),
    Stream(String),
    OwnScreen,
}

/// A size, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub const fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }
}

/// How wide the call popups are, by popup: each view draws to its own.
pub const DEVICE_WIDTH: f32 = 280.0;
pub const SHARE_WIDTH: f32 = 496.0;
pub const SOUNDBOARD_WIDTH: f32 = 460.0;
pub const DETAILS_WIDTH: f32 = 320.0;
