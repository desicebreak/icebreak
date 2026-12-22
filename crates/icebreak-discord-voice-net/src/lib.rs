//! Voice's transport: the call's and Go Live's connections to Discord's voice
//! servers, RTP and its pacing, congestion control, DAVE's end-to-end
//! encryption and Opus. It knows no account: a call opens with the
//! [`icebreak_discord_proto::snapshot::VoiceServer`] the service gives it.
//! See docs/discord/voice.md.

pub mod av_timing;
pub mod call_connection;
pub mod call_stats;
pub mod call_video;
pub mod congestion;
pub mod dave;
pub mod ogg_opus;
pub use icebreak_opus as opus;
pub mod pool;
pub mod rtp;
pub mod stream_connection;
pub mod voice;
pub mod voice_connection;
pub mod voice_qos;
pub mod voice_regions;
