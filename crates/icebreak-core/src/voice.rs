//! One persistent voice connection, owned by a native thread rather than the UI.
//! Matrix calls live in `matrix_voice` and Discord calls in `discord_voice`;
//! `runner` runs whichever one is joined, and `icebreak-model` holds what a
//! call is made of, which the audio, camera and stream modules share.

mod runner;

pub use icebreak_model::voice::*;
pub(crate) use runner::{Calls, Chosen, devices, trim_after_call};
pub use runner::{Controller, DEVICES, list_devices};

/// Sharing sound with a stream, which asks the system what a window is.
pub trait ShareAudio {
    /// Shares `audio` with the stream from now on: a window's application
    /// is remembered by its program, where the system names it.
    fn share_audio(&mut self, audio: StreamAudio);
}

impl ShareAudio for State {
    fn share_audio(&mut self, audio: StreamAudio) {
        let program = match audio {
            StreamAudio::Window(window) => {
                crate::audio_io::window_programs(&[window]).pop().flatten()
            }
            _ => None,
        };
        self.share_audio_of(audio, program);
    }
}
