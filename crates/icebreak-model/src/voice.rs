//! What a voice call is made of, as everything that shows or feeds one sees
//! it: its state and commands, devices and streams. The runner that starts
//! and drives a call is `runner`.
use std::sync::Arc;

use icebreak_text::i18n::later;

/// Why a screen share ended where no GPU encodes it: the stream worker says
/// it, and the voice panel shows it translated.
pub const NO_HARDWARE_ENCODING: &str =
    later("Screen sharing needs hardware video encoding, which isn't available on this computer.");

/// Why a camera didn't start where no GPU encodes it, which the voice panel
/// shows translated.
pub const NO_CAMERA_ENCODING: &str =
    later("Your camera needs hardware video encoding, which isn't available on this computer.");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Disconnected,
    Joining,
    Connected,
    Reconnecting,
    Leaving,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Participant {
    pub id: String,
    pub user: String,
    /// Who they are across calls, by Discord user id or Matrix user id, as
    /// `volume` remembers them.
    pub person: String,
    pub local: bool,
    pub muted: bool,
    /// Not hearing the call. MatrixRTC doesn't share this, so in Icebreak calls
    /// only this account's own shows.
    pub deafened: bool,
    /// Muted or deafened by a Discord server, which shows in red; `muted`
    /// and `deafened` say so too.
    pub server_muted: bool,
    /// Discord won't let them speak here (`suppress`), apart from any
    /// mute; never shown speaking.
    pub speaking_blocked: bool,
    pub server_deafened: bool,
    pub speaking: bool,
    /// False after this participant's media connection disappeared, for
    /// example when their client crashed. Their membership stays listed until
    /// it expires. A participant who never unmuted shows no media connection.
    pub connected: bool,
    /// Why audio may not flow with this participant, if Icebreak can tell.
    pub problem: Option<String>,
    /// Sharing their screen.
    pub streaming: bool,
    /// Their camera, while it's on and the call can show it.
    pub video: Option<crate::picture::Feed>,
    /// The address of their avatar; see [`crate::chat::DiscordCommand::Pictures`].
    pub avatar: Option<String>,
}

/// Sharing this account's screen in the call.
#[derive(Clone, Debug)]
pub struct Sharing {
    pub phase: SharePhase,
    pub resolution: Resolution,
    pub source_size: Option<(u32, u32)>,
    /// The source confirmed by the capture worker.
    pub source_title: Option<Arc<str>>,
    /// The stream is using CPU H264 after GPU encoding failed.
    pub gpu_encoding_fallback: bool,
    /// What's being shared, as the UI previews it.
    pub frames: Arc<crate::frames::Frames>,
    /// Who watches it, by user id, as Discord lists them.
    pub viewers: Vec<String>,
}

/// Watching someone's stream in the call; a call watches any number at once.
#[derive(Clone, Debug)]
pub struct Watching {
    /// Their user id, as in [`Participant::id`].
    pub user: String,
    pub name: String,
    /// Until the first picture shows.
    pub opening: bool,
    /// Their stream's pictures, once the worker has started.
    pub frames: Option<Arc<crate::frames::Frames>>,
    /// Who watches it, this account included, by user id, as Discord lists
    /// them.
    pub viewers: Vec<String>,
}

/// How large a shared screen is sent, as Discord's client offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    P480,
    P720,
    #[default]
    P1080,
    P1440,
    /// The screen's own size, up to 4K.
    Source,
}

impl Resolution {
    /// The largest outgoing frame. A source of another shape fits inside it.
    pub const fn bounds(self) -> (u32, u32) {
        match self {
            Self::P480 => (854, 480),
            Self::P720 => (1280, 720),
            Self::P1080 => (1920, 1080),
            Self::P1440 => (2560, 1440),
            Self::Source => (3840, 2160),
        }
    }
}

/// A Linux playback application as the sound server identifies it. Several
/// programs can use the same binary (for example Electron), and several
/// playback streams can belong to one application.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize, serde::Serialize)]
pub struct PlaybackApp {
    pub name: String,
    pub program: Option<String>,
}

/// Audio shared with Go Live. A window's id means nothing after a restart,
/// so its application is remembered by its program ([`State::stream_app`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamAudio {
    Off,
    #[default]
    All,
    /// The application owning this window, including its child processes.
    Window(u64),
    /// Matching playback streams, even when they start after going live.
    Playback(Arc<PlaybackApp>),
}

/// How a screen is shared: chosen before going live, and remembered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct StreamQuality {
    pub resolution: Resolution,
    /// Frames a second. Plugins can choose rates outside the menu presets.
    pub fps: u32,
    /// A sharper picture from more of the encoder's work, at about twice
    /// the CPU.
    #[serde(default)]
    pub high_quality: bool,
    /// A quality-oriented preset on the hardware encoder when available.
    #[serde(default)]
    pub gpu_high_quality: bool,
}

impl StreamQuality {
    /// Rates offered before going live and when changing a running stream.
    pub const FRAME_RATES: [u32; 4] = [5, 15, 30, 60];
}

impl Default for StreamQuality {
    fn default() -> Self {
        Self {
            resolution: Resolution::P1080,
            fps: 30,
            high_quality: false,
            gpu_high_quality: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharePhase {
    /// The system's dialog is asking what to share.
    Choosing,
    /// Captured, while Discord starts the stream and the video connects.
    Starting,
    /// Others in the call can watch.
    Live,
}

/// How the call's connection is doing, as Discord's client shows it: the
/// pings over the last few minutes, oldest first, in milliseconds; the
/// percentage of this account's packets lost on the way; and the voice
/// privacy code, 30 digits, while the call is end-to-end encrypted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkStats {
    pub pings: Vec<u16>,
    pub loss: Option<f32>,
    pub privacy_code: Option<String>,
    /// The screen this account shares, while it's live.
    pub stream: Option<StreamStats>,
    /// The stream this account watches, while it shows.
    pub watching: Option<WatchStats>,
}

/// How this account's shared screen goes out, as its stream worker reports
/// it each second: the encoder ("h264_nvenc", "x264"), the codec Discord
/// chose ("H264"), the size and frame rate sent, the kbit/s aimed for and
/// sent in the last second, and the keyframes viewers asked for and the
/// packets resent to them since the stream started.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct StreamStats {
    pub engine: String,
    pub codec: String,
    /// What's shared and its size before it's scaled to fit the stream:
    /// "2560×1440 screen".
    pub captured: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub target_kbps: u32,
    pub sent_kbps: u32,
    pub keyframe_requests: u64,
    /// The picture's packets sent since the stream started, not counting
    /// those sent again: what `resent` is a share of.
    pub packets: u64,
    pub resent: u64,
}

/// How a stream this account watches comes in and shows, as its worker
/// reports it each second: the decoder ("FFmpeg's H264 decoder"), the codec,
/// the size and the pictures shown in the last second, the kbit/s received
/// in it, and since watching began, the picture's packets received, those
/// never seen even after asking again, those a resend brought back, the
/// keyframes asked for, and the frames dropped because they wouldn't decrypt
/// or decode or the decoder was behind.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct WatchStats {
    pub decoder: String,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub received_kbps: u32,
    pub packets: u64,
    pub lost: u64,
    pub repaired: u64,
    pub keyframe_requests: u64,
    pub dropped: u64,
}

/// Reads the call's [`LinkStats`], which the call measures all along and
/// the UI copies out only while it shows them.
#[derive(Clone)]
pub struct Link(Arc<dyn Fn() -> LinkStats + Send + Sync>);

impl Link {
    pub fn new(read: impl Fn() -> LinkStats + Send + Sync + 'static) -> Self {
        Self(Arc::new(read))
    }

    pub fn read(&self) -> LinkStats {
        (self.0)()
    }
}

impl std::fmt::Debug for Link {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Link")
    }
}

/// How good the call's connection is, as Discord's client grades it for its
/// signal icon.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    #[default]
    Unknown,
    Fine,
    Average,
    Bad,
}

impl Quality {
    /// Bad past 500 ms or 10% of packets lost, average past 250 ms or 5%.
    pub fn of(ping: Option<u16>, loss: Option<f32>) -> Self {
        let loss = loss.unwrap_or(0.0);
        match ping {
            None => Self::Unknown,
            Some(ping) if ping > 500 || loss > 10.0 => Self::Bad,
            Some(ping) if ping > 250 || loss > 5.0 => Self::Average,
            Some(_) => Self::Fine,
        }
    }
}

/// This account's camera in a call.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CameraPhase {
    #[default]
    Off,
    /// Opening the camera, until its first picture.
    Starting,
    /// Filming into the call.
    On,
}

#[derive(Clone, Debug)]
pub struct State {
    pub phase: Phase,
    pub room: Option<String>,
    pub name: String,
    /// The microphone is off, by the user's own mute or by deafening.
    pub muted: bool,
    pub deafened: bool,
    /// Deafened with the user's own mute off: undeafening turns the
    /// microphone back on. Discord's client keeps the two apart the same
    /// way, so deafening and undeafening leaves the mute as it was.
    pub unmute_on_undeafen: bool,
    pub participants: Vec<Participant>,
    pub microphones: Vec<Device>,
    pub speakers: Vec<Device>,
    pub cameras: Vec<Device>,
    pub microphone: Option<String>,
    pub speaker: Option<String>,
    /// The chosen camera's id; none for the first one.
    pub camera: Option<String>,
    pub error: Option<String>,
    /// A problem that leaves the call usable, such as a participant who has
    /// not received this device's audio key.
    pub warning: Option<String>,
    pub sharing: Option<Sharing>,
    pub watching: Vec<Watching>,
    /// How the next screen share is sent.
    pub quality: StreamQuality,
    pub stream_audio: StreamAudio,
    /// The application chosen for the stream's sound, by its program's
    /// name, which outlives its windows and Icebreak: `stream_audio` is one
    /// of its windows once the share menu finds one, and everything until
    /// then.
    pub stream_app: Option<String>,
    /// This account's camera, turned on or starting.
    pub camera_phase: CameraPhase,
    /// The call carries camera video, so the camera can be turned on.
    pub can_film: bool,
    /// The call carries a screen share this account can send.
    pub can_share: bool,
    /// The call's connection, while it measures how it's doing, and how
    /// good it is.
    pub link: Option<Link>,
    /// The Discord voice gateway host, while connected.
    pub server_host: Option<Arc<str>>,
    pub link_quality: Quality,
    /// Media leaves end-to-end encrypted.
    pub end_to_end: bool,
    /// The soundboard's sounds this account may play in the call, in
    /// groups; none where the call has no soundboard, and empty while they
    /// load.
    pub soundboard: Option<Arc<[SoundGroup]>>,
}

/// A join sound the Discord account's settings give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinSound {
    /// The server it plays in; none for every server without its own.
    pub server: Option<String>,
    pub sound: String,
    /// The sound's own server; none for Discord's own.
    pub guild: Option<String>,
}

/// A group of soundboard sounds: the account's favourites, a server's, or
/// Discord's own.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundGroup {
    pub name: String,
    pub sounds: Vec<SoundChoice>,
}

/// A soundboard sound, as the soundboard offers it.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundChoice {
    pub id: String,
    pub name: String,
    /// Its Unicode emoji, or empty.
    pub emoji: String,
    /// Its custom emoji's picture.
    pub picture: Option<String>,
    /// Among the account's favourites.
    pub favorite: bool,
    /// The server it's from; none for Discord's own.
    pub guild: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            phase: Phase::Disconnected,
            room: None,
            name: String::new(),
            muted: true,
            deafened: false,
            unmute_on_undeafen: false,
            participants: vec![],
            microphones: vec![],
            speakers: vec![],
            cameras: vec![],
            microphone: None,
            speaker: None,
            camera: None,
            error: None,
            warning: None,
            sharing: None,
            watching: Vec::new(),
            quality: StreamQuality::default(),
            stream_audio: StreamAudio::default(),
            stream_app: None,
            camera_phase: CameraPhase::Off,
            can_film: false,
            can_share: false,
            link: None,
            server_host: None,
            link_quality: Quality::Unknown,
            end_to_end: false,
            soundboard: None,
        }
    }
}

impl State {
    pub fn speaking_blocked(&self) -> bool {
        self.participants
            .iter()
            .any(|person| person.local && person.speaking_blocked)
    }

    pub fn active(&self) -> bool {
        self.phase != Phase::Disconnected
    }

    /// Shares `audio` with the stream from now on, remembering a window's
    /// application by its `program`, where the system names it.
    pub fn share_audio_of(&mut self, audio: StreamAudio, program: Option<String>) {
        self.stream_audio = audio;
        self.stream_app = program;
    }

    pub fn disconnected(&mut self) {
        self.phase = Phase::Disconnected;
        self.room = None;
        self.participants.clear();
        self.muted = true;
        self.deafened = false;
        self.unmute_on_undeafen = false;
        self.warning = None;
        self.sharing = None;
        self.watching.clear();
        self.camera_phase = CameraPhase::Off;
        self.can_film = false;
        self.can_share = false;
        self.link = None;
        self.server_host = None;
        self.link_quality = Quality::Unknown;
        self.end_to_end = false;
        self.soundboard = None;
    }
}

#[derive(Clone)]
pub enum Command {
    Join(String),
    Leave,
    /// Unmuting while deafened undeafens too.
    Mute(bool),
    /// Deafening mutes as well; undeafening unmutes, unless the user had
    /// muted before.
    Deafen(bool),
    /// Deafens with the user's own mute off, as a call joined deafened and
    /// unmuted starts: the microphone stays off until undeafened.
    DeafenUnmuted,
    Devices,
    Microphone(String),
    Speaker(String),
    /// Film with the camera with this id from now on.
    Camera(String),
    /// Turn this account's camera on or off in the call.
    Video(bool),
    /// Share a screen or window with Discord's Go Live.
    GoLive {
        /// The quality preference remembered for next time.
        quality: StreamQuality,
        /// The resolution applied to this source.
        effective_resolution: Resolution,
    },
    /// Change outgoing audio without restarting the video. The choice is
    /// remembered for next time.
    StreamAudio(StreamAudio),
    /// Change one quality setting on an active stream.
    StreamResolution(Resolution),
    StreamFps(u32),
    /// Share the screen or window picked last in place of the one shared,
    /// keeping the stream; in a Wayland session, what the system's dialog picks.
    SwitchLive,
    StopLive,
    /// Play the soundboard sound with this id for everyone in the call.
    Soundboard(String),
    /// Play the soundboard sound with this id here only, to hear it first.
    PreviewSound(String),
    /// Add the soundboard sound with this id to the account's favourites,
    /// or take it out.
    FavoriteSound(String, bool),
    /// Watch the participant with this id's stream.
    Watch(String),
    /// Stop watching the stream of the participant with this id.
    StopWatching(String),
    /// Remove memberships this device left in voice channels, for example
    /// after Icebreak was killed. Ignored during a call.
    LeaveStale,
}

/// The system's microphones, speakers and cameras.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Devices {
    pub microphones: Vec<Device>,
    pub speakers: Vec<Device>,
    pub cameras: Vec<Device>,
}

/// Marks a device id made from the device's name.
pub const NAMED: &str = "name:";

/// What the voice panel says for `error`. Icebreak's own messages are
/// sentences and show as they are; a library's or the system's words, such
/// as PipeWire's "error input enum formats: No such file or directory" or
/// "No such file or directory (os error 2)", go to the log, and the panel
/// says `missing` when they name a device that isn't there, or `failed`.
pub fn said(error: &str, failed: &str, missing: &str) -> String {
    if is_sentence(error) {
        return error.to_owned();
    }
    let gone = [
        "No such file or directory",
        "No such device",
        "No such entity",
        "not found",
    ]
    .iter()
    .any(|words| error.contains(words));
    tracing::warn!(error, gone, "said plainly in the voice panel");
    if gone { missing } else { failed }.to_owned()
}

/// Whether `text` is one of Icebreak's messages: a capitalised sentence with
/// its stop, and no error code. A library's words start lowercase, as in
/// `context: cause` chains, or lack the stop.
fn is_sentence(text: &str) -> bool {
    text.chars().next().is_some_and(char::is_uppercase)
        && text.ends_with(['.', '!', '?'])
        && !text.contains("(os error")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_voice_panel_says_a_libraries_error_plainly() {
        let camera = |error| {
            said(
                error,
                "Could not start your camera.",
                "No camera found. Connect one and try again.",
            )
        };
        // Icebreak's own sentences stay as they are.
        assert_eq!(
            camera("Could not start your camera. It may be in use by another app."),
            "Could not start your camera. It may be in use by another app."
        );
        assert_eq!(
            camera("Lost the stream: the server went away."),
            "Lost the stream: the server went away."
        );
        // PipeWire's and the system's words don't reach the panel.
        assert_eq!(
            camera("error input enum formats: No such file or directory"),
            "No camera found. Connect one and try again."
        );
        assert_eq!(
            camera("could not open the video frames file: No such file or directory (os error 2)"),
            "No camera found. Connect one and try again."
        );
        assert_eq!(
            camera("No such entity"),
            "No camera found. Connect one and try again."
        );
        assert_eq!(
            camera("error alloc buffers: Invalid argument"),
            "Could not start your camera."
        );
        assert_eq!(camera("Input/output error"), "Could not start your camera.");
        assert_eq!(camera("task 12 panicked"), "Could not start your camera.");
        assert_eq!(camera(""), "Could not start your camera.");
    }
}
