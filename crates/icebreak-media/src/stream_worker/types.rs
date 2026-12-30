use super::*;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Job {
    /// Captures `source`, writing frames that fit `width` by `height` to the
    /// frames file at `frames`.
    Share {
        source: Source,
        #[serde(default)]
        hide_cursor: bool,
        #[serde(default)]
        audio: StreamAudio,
        frames: PathBuf,
        width: u32,
        height: u32,
        fps: u32,
        /// The most the share may take from the uplink.
        #[serde(default)]
        ceiling: Ceiling,
        /// How hard the CPU's encoder works on each frame.
        #[serde(default)]
        effort: Effort,
        /// Encoding on the GPU's encoder, where it has one.
        #[serde(default)]
        hardware: bool,
        /// The GPU the window draws on, which captures and encodes a screen
        /// the portal picks where it encodes H264, and the window previews
        /// its pictures over the socket it handed the worker.
        #[serde(default)]
        gpu: Option<GpuTarget>,
        /// What encodes it, as an earlier share on this GPU found; none
        /// asks each GPU, and reports what it found.
        #[serde(default)]
        engines: Option<Engines>,
    },
    /// Receives and decodes the stream at `server`, writing pictures that
    /// fit `width` by `height` to the frames file at `frames`.
    Watch {
        server: StreamServer,
        frames: PathBuf,
        width: u32,
        height: u32,
        /// Where the stream's sound plays: the call's speakers, or the
        /// default output.
        #[serde(default)]
        speakers: Option<String>,
        /// Deafened in the call, so the stream's sound stays quiet.
        #[serde(default)]
        deafened: bool,
        /// How loud its sound plays; see [`icebreak_audio::volume`].
        #[serde(default = "as_it_comes")]
        volume: f32,
        /// The GPU to decode on in hardware, sending each picture as a
        /// DMA-BUF over the socket the window handed the worker (Linux) or
        /// in a shared texture (Windows). Without one, nothing decodes on
        /// Linux, and the CPU decodes what it does into the frames file
        /// elsewhere: only VP8 on Windows.
        #[serde(default)]
        gpu: Option<GpuTarget>,
        /// Only the sound: the window draws on the CPU, which shows no
        /// video.
        #[serde(default)]
        sound_only: bool,
    },
    /// Plays the video file at `file`, which may still be downloading,
    /// writing pictures that fit `width` by `height` to the frames file at
    /// `frames`; see [`crate::video_player`]. With `audio`, it's a sound
    /// file, whose sound alone plays.
    Play {
        file: PathBuf,
        /// Its size, when known before it's downloaded.
        size: Option<u64>,
        frames: PathBuf,
        width: u32,
        height: u32,
        speakers: Option<String>,
        volume: f32,
        #[serde(default)]
        audio: bool,
        /// The GPU to decode the pictures on where it can, sending them
        /// over the socket the window handed the worker (Linux).
        #[serde(default)]
        gpu: Option<GpuTarget>,
    },
    /// Decodes a call's cameras on the GPU `gpu` names, each picture sent
    /// to the window over the socket it handed the worker, as the stream of
    /// its sender's user id. Says what it decodes with [`Report::Decodes`],
    /// then takes the cameras' frames on its standard input as
    /// `camera_wire` lays them out; see `CameraWorker`. Linux only.
    Cameras { gpu: GpuTarget },
    /// Takes a picture of each screen and window, by the ids [`shareable`]
    /// listed them with, scaled down to fit `width` by `height`, for the
    /// share menu to show. Each comes as a [`Report::Screen`].
    Glance {
        screens: Vec<u64>,
        #[serde(default)]
        windows: Vec<u64>,
        width: u32,
        height: u32,
    },
}

impl Job {
    /// What the job is, for the log.
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Self::Share { .. } => "share",
            Self::Watch { .. } => "watch",
            Self::Play { .. } => "play",
            Self::Glance { .. } => "glance",
            Self::Cameras { .. } => "cameras",
        }
    }

    /// The size its pictures fit in.
    pub(super) fn bounds(&self) -> (u32, u32) {
        match *self {
            Self::Share { width, height, .. }
            | Self::Watch { width, height, .. }
            | Self::Play { width, height, .. }
            | Self::Glance { width, height, .. } => (width, height),
            // Each camera at its own size.
            Self::Cameras { .. } => (0, 0),
        }
    }
}

/// The encoders a share may use, best first.
#[cfg(target_os = "linux")]
pub type Engines = Vec<icebreak_media_hw::linux::share::Engine>;
/// None off Linux, where a share finds its encoder as it starts.
#[cfg(not(target_os = "linux"))]
pub type Engines = Vec<()>;

/// The GPU the window draws on, for a watched stream to decode on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuTarget {
    /// Its render node, such as `/dev/dri/renderD128`.
    pub node: PathBuf,
    /// The `(fourcc, modifier)` pairs the window imports; the GPU's
    /// pictures go to it only in one of these. Empty when it didn't say.
    #[serde(default)]
    pub importable: Vec<(u32, u64)>,
    /// On Windows, the shared memory the window takes its pictures from,
    /// which also names its adapter.
    #[cfg(windows)]
    #[serde(default)]
    pub pictures: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// A screen or window the person picks in the system's dialog, or what
    /// they picked from [`shareable`] where there's none.
    Screen,
    /// A screen by the id [`shareable`] listed it with.
    Display(u64),
    /// A window by the id [`shareable`] listed it with.
    Window(u64),
    /// A camera by its id in [`crate::camera::list`], such as OBS's virtual
    /// camera.
    Camera(String),
    /// Moving colour bars, for testing without a screen to capture.
    TestPattern,
}

/// Whether the system's dialog, the screen sharing portal, picks the screen or
/// window to share, rather than Icebreak listing them: on Android, and in a
/// Wayland session.
/// In any other Linux session X11 lists what there is and captures it: XFCE,
/// for one, has no screen sharing portal on X11.
pub fn portal_picks() -> bool {
    cfg!(target_os = "android")
        || cfg!(target_os = "linux")
            && wayland_session(
                std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
                std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty()),
            )
}

/// Whether a session of this `kind`, in `XDG_SESSION_TYPE`, with a Wayland
/// display named or not, is a Wayland one. A compositor started from a
/// console or by some login managers leaves the kind unset or `tty`; only
/// `x11` says the display named isn't the session's own. Taken for X11, such
/// a session would share Xwayland's screen, which is black.
pub(super) fn wayland_session(kind: Option<&str>, wayland_display: bool) -> bool {
    wayland_display && kind != Some("x11")
}

/// A screen, window or camera [`shareable`] lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shareable {
    pub source: Source,
    pub title: String,
    /// The program a window belongs to, where the system names it
    /// ([`icebreak_audio::audio_io::window_programs`]).
    pub program: Option<String>,
}

/// What Icebreak can share: the screens, then the windows, unless
/// [`portal_picks`], then the cameras. On Windows, Icebreak's own windows
/// aren't among them, nor its console's.
pub fn shareable() -> Vec<Shareable> {
    let mut listed = desktop_capture::screens_and_windows();
    listed.extend(crate::camera::list().into_iter().map(|device| Shareable {
        source: Source::Camera(device.id),
        title: device.name,
        program: None,
    }));
    listed
}

/// What [`Source::Screen`] shares: the pick from [`shareable`] in the share
/// menu, until another. Where [`portal_picks`], the pick may be
/// [`Source::Screen`] itself, which the system's dialog picks.
pub(super) static PICKED: Mutex<Source> = Mutex::new(Source::Screen);

/// Shares `source` from now on where [`Source::Screen`] is asked for.
pub fn pick(source: Source) {
    *PICKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = source;
}

/// `source`, with [`Source::Screen`] as what was picked.
pub(super) fn picked(source: Source) -> Source {
    match source {
        Source::Screen => PICKED
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone(),
        source => source,
    }
}

/// What Icebreak tells a running job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    /// Send the video to the server Discord started the stream on.
    Send(StreamServer),
    /// Share this screen or window in place of the one shared, once it gives
    /// a picture; where [`portal_picks`], what the system's dialog picks. The
    /// stream goes on with the one shared until then, and when the dialog is
    /// cancelled.
    Switch(Source),
    /// Change outgoing audio independently of the picture.
    Audio(StreamAudio),
    Quality {
        resolution: Resolution,
        fps: u32,
    },
    /// Play a watched stream's sound, or not, as being deafened changes.
    Hear(bool),
    /// Play a watched stream's or a video's sound this loud.
    Volume(f32),
    /// Play the video, from the start once it has ended.
    Play,
    Pause,
    /// Move to this many milliseconds into the video.
    Seek(u64),
    /// Draw the video's pictures to fit this.
    Size {
        width: u32,
        height: u32,
    },
    /// These bytes of the video's file arrived, `from` up to `to`; `size`
    /// is the whole file's, once known.
    Arrived {
        from: u64,
        to: u64,
        size: Option<u64>,
    },
    /// The video's file finished downloading, with this size; none when the
    /// download failed.
    Downloaded {
        size: Option<u64>,
    },
}

pub(super) fn as_it_comes() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Report {
    /// The worker opened the frames file.
    Ready,
    /// Audio could not be captured; video continues without it.
    AudioError(String),
    /// Whether the stream is on x264 after a GPU encoder it had failed, or
    /// gave way to an H264 the GPU doesn't encode.
    GpuEncodingFallback { active: bool },
    /// Sharing: the desktop's dialog couldn't ask for another screen, with
    /// what the voice panel says; the same one stays shared.
    NotSwitched(String),
    /// Frames are flowing, at this size after scaling.
    Sharing { width: u32, height: u32 },
    /// The source dimensions before scaling, for the live quality menu.
    SourceSize { width: u32, height: u32 },
    /// The current capture has produced its first frame.
    SourceTitle(String),
    /// Sharing: the video reaches the stream server. Watching: the first
    /// picture is on screen.
    Streaming,
    /// Sharing: how the stream goes out, once a second while it's live.
    Sending(StreamStats),
    /// Watching: how the stream comes in and shows, once a second.
    Receiving(WatchStats),
    /// Watching: no decoder here takes the stream's video, which only its
    /// sound plays without. On Linux video decodes only on the GPU.
    Undecodable,
    /// Sharing: a preview of the stream for Discord to show, a JPEG as a
    /// data URI. The first comes once a picture isn't black, then one every
    /// 5 minutes, as Discord's client sends them.
    Preview { thumbnail: String },
    /// The video file opened: how long it plays, when it says, its
    /// pictures' size, and whether its sound plays.
    Opened {
        duration_ms: Option<u64>,
        width: u32,
        height: u32,
        sound: bool,
    },
    /// The video waits for this byte of its file, which hasn't arrived.
    Needs { at: u64 },
    /// The video played to its end, and waits there.
    Finished,
    /// A sound file, which has no pictures to carry its time, has played
    /// this far, a few times a second and after each move.
    Played { time_ms: u64 },
    /// A picture of the screen [`shareable`] listed by `id`, for
    /// [`Job::Glance`]: RGBA pixels, `width` by `height`.
    Screen {
        id: u64,
        source_width: u32,
        source_height: u32,
        /// A window thumbnail, rather than a display thumbnail.
        #[serde(default)]
        window: bool,
        width: u32,
        height: u32,
        #[serde(with = "base64_pixels")]
        rgba: Vec<u8>,
    },
    /// Sharing: what encodes a share here, as the worker found it, for the
    /// next share to start without asking each GPU again.
    Engines(Engines),
    /// Cameras: the codecs the GPU decodes, most wanted first, which may be
    /// none.
    Decodes(Vec<Codec>),
    /// The job ended: without an error when it was told to stop.
    Ended { error: Option<String> },
}

/// Pixels in a report as base64: a third bigger than they are, where JSON's
/// array of numbers would be up to four times.
mod base64_pixels {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(pixels: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(pixels))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
        // base64 has nothing JSON escapes, so the line lends it as it is.
        let text = <&str>::deserialize(deserializer)?;
        STANDARD.decode(text).map_err(serde::de::Error::custom)
    }
}
