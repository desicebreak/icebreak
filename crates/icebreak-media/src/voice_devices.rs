//! What a voice call asks of the machine, whichever network it's on: the
//! devices to choose from, the choices kept on disk, and sharing a window's
//! sound. The call itself is the network's; Discord's is
//! `icebreak-discord-voice`, Matrix's is in `icebreak-core`.

use std::{path::Path, sync::Arc};

use anyhow::Result;
use icebreak_model::voice::{Devices, PlaybackApp, State, StreamAudio, StreamQuality};

/// The system's devices, listed without opening any of them.
pub fn list_devices() -> Result<Devices> {
    let mut devices = icebreak_audio::audio_io::listing::list_devices()?;
    devices.cameras = crate::camera::list();
    Ok(devices)
}

/// Lists the cameras and the audio devices into `state`.
pub fn devices(state: &mut State) -> Result<()> {
    state.cameras = crate::camera::list();
    icebreak_audio::audio_io::listing::audio_devices(state)
}

/// glibc keeps the heap a call freed for reuse, 17-20 MiB in a fake Discord
/// call with the microphone on, so Icebreak would stay at its size in the call.
/// Return it once the call has finished freeing it: its audio threads and
/// connections close on their own after it ends, and a Discord call had freed
/// everything 2 s after leaving. Turning a camera off frees its picture
/// buffers the same way.
pub fn trim_after_call() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    tokio::task::spawn_local(async {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> std::ffi::c_int;
        }
        // SAFETY: malloc_trim only returns unused allocator pages to the OS.
        unsafe { malloc_trim(0) };
    });
}

/// The file in Icebreak's data folder that remembers the chosen devices.
pub const DEVICES: &str = "devices.toml";

/// The devices, stream quality and stream audio chosen on this machine,
/// kept beside its other local files.
#[derive(Default, serde::Deserialize, serde::Serialize)]
pub struct Chosen {
    pub microphone: Option<String>,
    pub speaker: Option<String>,
    #[serde(default)]
    pub camera: Option<String>,
    #[serde(default)]
    pub audio: ChosenAudio,
    #[serde(default)]
    pub quality: StreamQuality,
}

/// Keep Linux playback identities and Windows program names across restarts.
/// A window's id is valid only for the life of that window.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChosenAudio {
    Off,
    #[default]
    All,
    Application(String),
    Playback(Arc<PlaybackApp>),
}

impl ChosenAudio {
    pub fn of(state: &State) -> Self {
        match (&state.stream_audio, &state.stream_app) {
            (StreamAudio::Playback(app), _) => Self::Playback(app.clone()),
            (StreamAudio::Off, _) => Self::Off,
            (_, Some(program)) => Self::Application(program.clone()),
            _ => Self::All,
        }
    }

    /// What a new start shares, and the application to look for: its sound
    /// alone once the share menu finds a window of it, and everything
    /// until then.
    pub fn restored(self) -> (StreamAudio, Option<String>) {
        match self {
            Self::Off => (StreamAudio::Off, None),
            Self::All => (StreamAudio::All, None),
            Self::Application(program) => (StreamAudio::All, Some(program)),
            Self::Playback(app) => (StreamAudio::Playback(app), None),
        }
    }
}

impl Chosen {
    pub fn read(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn write(path: Option<&Path>, state: &State) {
        let Some(path) = path else { return };
        let chosen = Self {
            microphone: state.microphone.clone(),
            speaker: state.speaker.clone(),
            camera: state.camera.clone(),
            audio: ChosenAudio::of(state),
            quality: state.quality,
        };
        let result = toml::to_string_pretty(&chosen)
            .map_err(std::io::Error::other)
            .and_then(|text| std::fs::write(path, text));
        if let Err(error) = result {
            tracing::warn!(%error, "could not remember the chosen devices and stream choices");
        }
    }
}

/// Sharing sound with a stream, which asks the system what a window is.
pub trait ShareAudio {
    /// Shares `audio` with the stream from now on: a window's application
    /// is remembered by its program, where the system names it.
    fn share_audio(&mut self, audio: StreamAudio);
}

impl ShareAudio for State {
    fn share_audio(&mut self, audio: StreamAudio) {
        let program = match audio {
            StreamAudio::Window(window) => icebreak_audio::audio_io::window_programs(&[window])
                .pop()
                .flatten(),
            _ => None,
        };
        self.share_audio_of(audio, program);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use icebreak_audio::audio_io::listing::device_id;
    use icebreak_model::voice::{Ceiling, Resolution};

    #[test]
    fn devices_without_a_guid_are_known_by_name_and_choices_stay_on_disk() {
        assert_eq!(device_id("", "Null Output"), "name:Null Output");
        assert_eq!(device_id("{0.0.1}", "Speakers"), "{0.0.1}");
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(DEVICES);
        assert!(Chosen::read(&path).microphone.is_none());
        let state = State {
            microphone: Some("name:USB Microphone".into()),
            speaker: Some("name:Null Output".into()),
            camera: Some("usb-0000:00:14.0-1".into()),
            quality: StreamQuality {
                resolution: Resolution::Source,
                fps: 60,
                high_quality: true,
                ceiling: Ceiling::Sharp,
            },
            ..Default::default()
        };
        Chosen::write(Some(&path), &state);
        let chosen = Chosen::read(&path);
        assert_eq!(chosen.microphone.as_deref(), Some("name:USB Microphone"));
        assert_eq!(chosen.speaker.as_deref(), Some("name:Null Output"));
        assert_eq!(chosen.camera.as_deref(), Some("usb-0000:00:14.0-1"));
        assert_eq!(chosen.quality, state.quality);
        // Choices saved before there was a quality or audio to choose still
        // load.
        std::fs::write(&path, b"speaker = \"name:Null Output\"\n").unwrap();
        assert_eq!(Chosen::read(&path).quality, StreamQuality::default());
        assert_eq!(Chosen::read(&path).audio, ChosenAudio::All);
        // A file written when GPUs had a quality setting of their own.
        let with_gpu_quality: StreamQuality = toml::from_str(
            "resolution = \"p1080\"\nfps = 30\nhigh_quality = true\ngpu_high_quality = true\n",
        )
        .unwrap();
        assert!(with_gpu_quality.high_quality);
        assert_eq!(with_gpu_quality.ceiling, Ceiling::Balanced);
        std::fs::write(&path, b"not = [toml").unwrap();
        assert!(Chosen::read(&path).speaker.is_none());
    }

    #[test]
    fn the_streams_audio_stays_on_disk_an_application_by_its_program() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(DEVICES);
        let kept = |state: &State| {
            Chosen::write(Some(&path), state);
            Chosen::read(&path).audio.restored()
        };
        let mut state = State::default();
        assert_eq!(kept(&state), (StreamAudio::All, None));
        state.share_audio(StreamAudio::Off);
        assert_eq!(kept(&state), (StreamAudio::Off, None));
        let music = StreamAudio::Playback(Arc::new(PlaybackApp {
            name: "Music".into(),
            program: Some("player".into()),
        }));
        state.share_audio(music.clone());
        assert_eq!(kept(&state), (music, None));

        // A window's id isn't kept: its application is, and until the share
        // menu finds a window of it everything is shared.
        state.stream_audio = StreamAudio::Window(42);
        state.stream_app = Some("game.exe".into());
        let restored = kept(&state);
        assert_eq!(restored, (StreamAudio::All, Some("game.exe".into())));
        // Still looked for after a start it wasn't running in.
        (state.stream_audio, state.stream_app) = restored;
        assert_eq!(kept(&state).1.as_deref(), Some("game.exe"));
        // A window whose program the system doesn't name is shared this
        // time only, and another choice forgets the application.
        state.stream_audio = StreamAudio::Window(7);
        state.stream_app = None;
        assert_eq!(kept(&state), (StreamAudio::All, None));
        state.stream_app = Some("game.exe".into());
        state.share_audio(StreamAudio::All);
        assert_eq!(kept(&state), (StreamAudio::All, None));
    }
}
