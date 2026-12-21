use livekit_api::signal_client::SignalError;

/// What can go wrong in a room.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The signal connection failed or was refused.
    #[error("LiveKit signalling: {0}")]
    Signal(#[from] SignalError),
    /// The WebRTC stack refused an SDP, a candidate or a frame.
    #[error("WebRTC: {0}")]
    Rtc(#[from] str0m::RtcError),
    /// A socket couldn't be opened or used.
    #[error("network: {0}")]
    Io(#[from] std::io::Error),
    /// The server sent something this client doesn't understand, or didn't
    /// answer in time.
    #[error("LiveKit protocol: {0}")]
    Protocol(String),
    /// A [`crate::TokenSource`] couldn't give a new token.
    #[error("a new token: {0}")]
    Token(String),
    /// The audio codec refused a format or a frame.
    #[error("audio codec: {0}")]
    Codec(String),
    /// The room, or the publication, is gone.
    #[error("the room is closed")]
    Closed,
}
