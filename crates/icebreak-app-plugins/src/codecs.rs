//! The codecs a plugin's recordings and sounds use, which no network owns:
//! the assembler puts them in the network taps.

use icebreak_app_state::state::VoiceEncoder;

/// An Opus encoder of one channel at `bitrate`, for a recording.
pub fn opus_encoder(bitrate: i32) -> anyhow::Result<Box<dyn VoiceEncoder>> {
    let encoder = icebreak_opus::Encoder::new(1, icebreak_opus::Application::Voice, bitrate)?;
    Ok(Box::new(Opus(encoder)))
}

/// Reads a sound a WAV reader doesn't, such as a plugin's MP3 or Ogg, whole
/// into 48 kHz interleaved stereo.
pub use icebreak_media::sound_file::decode as decode_sound;

/// The same, a piece at a time while `each` says to go on.
pub fn stream_sound(data: &[u8], each: &mut dyn FnMut(&[i16]) -> bool) -> anyhow::Result<()> {
    icebreak_media::sound_file::stream(data, each)
}

struct Opus(icebreak_opus::Encoder);

impl VoiceEncoder for Opus {
    fn encode_float(&mut self, frame: &[f32], packet: &mut [u8]) -> anyhow::Result<usize> {
        self.0.encode_float(frame, packet)
    }
}
