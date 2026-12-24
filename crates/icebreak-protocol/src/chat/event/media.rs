//! What a network says of media: pictures, images, videos, voice messages
//! and saved files.

use super::*;

/// What a network says of media, in answer to a [`MediaCommand`].
pub enum MediaEvent {
    /// The video [`MediaCommand::PlayVideo`] plays, as it changes; none once it stops.
    Video(Option<Video>),
    /// The voice message [`MediaCommand::PlayVoiceMessage`] plays, as it
    /// changes; none once it stops.
    VoiceMessage(Option<VoicePlayback>),
    /// An image [`MediaCommand::ViewImage`] asked for, or why it can't show.
    Image {
        request: u64,
        room: String,
        item: String,
        index: usize,
        picture: Result<Arc<Picture>, &'static str>,
    },
    /// Live elapsed time and recent amplitude bars while recording a voice message.
    VoiceRecordingProgress {
        room: String,
        duration_ms: u64,
        levels: Vec<u8>,
    },
    /// Voice recording finished sending, or failed to start/record/send.
    VoiceRecordingEnded(Result<(), String>),
    /// A picture [`MediaCommand::Pictures`] asked for, decoded.
    Picture { url: String, picture: Arc<Picture> },
    /// A picture [`MediaCommand::Pictures`] asked for that there isn't, by
    /// address, so nothing waits for it.
    NoPicture(String),
    Saved {
        room: String,
        name: String,
        result: Result<(), &'static str>,
    },
    /// The picture [`MediaCommand::CopyAttachment`] downloaded: the file as it
    /// came, for the clipboard; or why it couldn't.
    Copied(Result<Vec<u8>, &'static str>),
}
