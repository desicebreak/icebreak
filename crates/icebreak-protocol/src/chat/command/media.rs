//! What the UI asks of media: attachments, pictures, videos and voice
//! messages, played or recorded.

use super::*;

/// What the UI asks of attachments, pictures, videos and voice messages.
#[derive(Clone)]
pub enum MediaCommand {
    /// Save the attachment at `index` in an item's attachments.
    SaveAttachment {
        room: String,
        item: String,
        index: usize,
        path: PathBuf,
    },
    /// Download the picture of the attachment at `index` in an item's
    /// attachments, for the clipboard; it arrives as [`MediaEvent::Copied`].
    CopyAttachment {
        room: String,
        item: String,
        index: usize,
    },
    /// Download an image attachment at viewing size; it arrives as
    /// [`MediaEvent::Image`].
    ViewImage {
        request: u64,
        room: String,
        item: String,
        index: usize,
    },
    /// Play an attachment's video where its poster shows, at most `width`
    /// by `height` pixels, on `speakers`, stopping any other; it goes as
    /// [`MediaEvent::Video`].
    PlayVideo {
        room: String,
        item: String,
        index: usize,
        width: u32,
        height: u32,
        speakers: Option<String>,
    },
    /// Control the video playing.
    Video(VideoCommand),
    /// Play a voice message's recording on `speakers`, from where it was
    /// paused, or from the start in place of any other; it goes as
    /// [`MediaEvent::VoiceMessage`].
    PlayVoiceMessage {
        room: String,
        item: String,
        speakers: Option<String>,
        tuning: VoiceTuning,
    },
    /// Move a voice message to `at_ms` into its recording, playing or
    /// paused as it was; in place of any other, it loads to wait there
    /// paused on `speakers`.
    MoveVoiceMessage {
        room: String,
        item: String,
        at_ms: u64,
        speakers: Option<String>,
        tuning: VoiceTuning,
    },
    /// Pause the voice message playing.
    PauseVoiceMessage,
    /// Play the voice message playing as fast and loud as this says.
    TuneVoiceMessage(VoiceTuning),
    /// Downloads these pictures for the disk cache alone, decoding none and
    /// holding none in memory: what a start prefetches so that the picker's
    /// first look finds its emoji kept. See [`Pictures::prefetch`].
    PrefetchPictures(Vec<String>),
    /// The same, decoding each too, behind any picture asked for with
    /// [`MediaCommand::Pictures`]: each comes back as [`MediaEvent::Picture`].
    /// What the pickers hold before they open.
    WarmPictures(Vec<String>),
    /// Download server icons and avatars by address. Each that arrives comes
    /// back as [`MediaEvent::Picture`], and one there isn't as
    /// [`MediaEvent::NoPicture`]; one Discord is slow with says nothing.
    Pictures(Vec<String>),
    /// Calls off the downloads of these pictures, asked for with
    /// [`MediaCommand::Pictures`], that haven't come yet: nothing will show
    /// them.
    CancelPictures(Vec<String>),
    /// Drop the cache's references to decoded previews. Rows still on
    /// screen keep their own pictures.
    ReleasePreviews,
    /// Start recording a Discord voice message from `device` (or default mic).
    StartVoiceRecording {
        room: String,
        device: Option<String>,
    },
    /// Cancel and discard the active voice message recording.
    CancelVoiceRecording,
    /// Stop the active recording for `room`, upload, and send as a voice message.
    SendVoiceRecording {
        room: String,
        reply_to: Option<String>,
        reply_ping: bool,
    },
}

impl MediaCommand {
    /// Which network carries it out: the room's, or Discord's, whose videos
    /// and voice messages alone play for now.
    pub(super) fn route(&self) -> Route {
        match self {
            Self::SaveAttachment { room, .. }
            | Self::CopyAttachment { room, .. }
            | Self::ViewImage { room, .. }
            | Self::PlayVideo { room, .. }
            | Self::PlayVoiceMessage { room, .. }
            | Self::MoveVoiceMessage { room, .. } => Route::of(room),
            _ => Route::Discord,
        }
    }
}
