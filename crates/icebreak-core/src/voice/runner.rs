//! Runs one voice call at a time on a native thread, on the network the
//! channel is from, and remembers the devices chosen.
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use anyhow::{Context, Result};
#[cfg(feature = "discord")]
use icebreak_discord::service::Discord;
use tokio::sync::{mpsc, watch};

#[cfg(test)]
use super::Resolution;
use super::{Command, Devices, Phase, PlaybackApp, State, StreamAudio, StreamQuality, said};
#[cfg(feature = "matrix")]
use crate::session::SessionLease;

/// The system's devices, listed without opening any of them.
pub fn list_devices() -> Result<Devices> {
    let mut state = State::default();
    devices(&mut state)?;
    Ok(Devices {
        microphones: state.microphones,
        speakers: state.speakers,
        cameras: state.cameras,
    })
}

pub(crate) fn devices(state: &mut State) -> Result<()> {
    state.cameras = crate::camera::list();
    crate::audio_io::listing::audio_devices(state)
}

/// The networks whose voice channels can be joined, one call at a time.
pub(crate) struct Calls {
    /// The session lease holds the SDK store lock until native departure finishes.
    #[cfg(feature = "matrix")]
    pub session: SessionLease,
    /// The linked Discord account, which linking or unlinking changes while
    /// Icebreak runs.
    #[cfg(feature = "discord")]
    pub discord: watch::Receiver<Option<Discord>>,
}

pub struct Controller {
    commands: Option<mpsc::UnboundedSender<Command>>,
    pub states: watch::Receiver<State>,
    thread: Option<thread::JoinHandle<()>>,
    // What `restart` starts again with.
    #[cfg(feature = "matrix")]
    devices: Option<PathBuf>,
    #[cfg(all(feature = "matrix", feature = "discord"))]
    discord: watch::Receiver<Option<Discord>>,
}

impl Controller {
    #[cfg(all(test, feature = "matrix", target_os = "linux"))]
    pub(crate) fn start(session: SessionLease) -> Result<Self> {
        let calls = Calls {
            session,
            #[cfg(feature = "discord")]
            discord: watch::channel(None).1,
        };
        Self::start_remembering(calls, None)
    }

    /// Starts with the devices chosen earlier on this machine, and saves each
    /// new choice to `devices`, a file that never leaves it.
    pub(crate) fn start_remembering(calls: Calls, devices: Option<PathBuf>) -> Result<Self> {
        #[cfg(all(feature = "matrix", feature = "discord"))]
        let discord = calls.discord.clone();
        #[cfg(feature = "matrix")]
        let remembered = devices.clone();
        let (commands, receiver) = mpsc::unbounded_channel();
        let mut initial = State::default();
        if let Some(path) = &devices {
            let chosen = Chosen::read(path);
            initial.microphone = chosen.microphone;
            initial.speaker = chosen.speaker;
            initial.camera = chosen.camera;
            initial.quality = chosen.quality;
            (initial.stream_audio, initial.stream_app) = chosen.audio.restored();
        }
        let (states, snapshots) = watch::channel(initial.clone());
        let worker = thread::Builder::new()
            .name("icebreak-voice".into())
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                match runtime {
                    Ok(runtime) => runtime.block_on(
                        tokio::task::LocalSet::new()
                            .run_until(worker(calls, receiver, states, initial, devices)),
                    ),
                    Err(_) => {
                        states.send_modify(|state| {
                            state.error = Some(
                                "Could not start voice. Restart Icebreak and try again.".into(),
                            );
                        });
                    }
                }
            })
            .context("could not start voice worker")?;
        Ok(Self {
            commands: Some(commands),
            states: snapshots,
            thread: Some(worker),
            #[cfg(feature = "matrix")]
            devices: remembered,
            #[cfg(all(feature = "matrix", feature = "discord"))]
            discord,
        })
    }

    /// Starts the worker again after `stop`, as after a failed sign-out.
    #[cfg(feature = "matrix")]
    pub(crate) fn restart(&mut self, session: SessionLease) {
        let calls = Calls {
            session,
            #[cfg(feature = "discord")]
            discord: self.discord.clone(),
        };
        if let Ok(controller) = Self::start_remembering(calls, self.devices.clone()) {
            *self = controller;
        }
    }

    pub fn command(&self, command: Command) -> bool {
        self.commands
            .as_ref()
            .is_some_and(|sender| sender.send(command).is_ok())
    }

    pub async fn stop(&mut self) {
        self.commands.take();
        if let Some(worker) = self.thread.take() {
            let _ = tokio::task::spawn_blocking(move || worker.join()).await;
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        self.commands.take();
        // Shutdown is bounded by the join and departure deadlines. Keep the
        // process alive long enough to leave Matrix and release audio devices.
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

async fn worker(
    calls: Calls,
    mut commands: mpsc::UnboundedReceiver<Command>,
    snapshots: watch::Sender<State>,
    mut state: State,
    remembered: Option<PathBuf>,
) {
    while let Some(command) = commands.recv().await {
        match command {
            Command::Join(id) => {
                state.error = None;
                state.room = Some(id.clone());
                state.name.clear();
                state.phase = Phase::Joining;
                state.muted = true;
                state.deafened = false;
                state.unmute_on_undeafen = false;
                snapshots.send_replace(state.clone());
                let result = join(
                    &calls,
                    id,
                    &mut state,
                    &mut commands,
                    &snapshots,
                    remembered.as_deref(),
                )
                .await;
                if let Err(error) = result {
                    let ended = "Voice ended. Join again to reconnect.";
                    state.error = Some(said(&error.to_string(), ended, ended));
                }
                state.disconnected();
                trim_after_call();
            }
            Command::Devices => match devices(&mut state) {
                Ok(()) => state.error = None,
                Err(error) => state.error = Some(error.to_string()),
            },
            Command::Microphone(id) => {
                state.microphone = Some(id);
                Chosen::write(remembered.as_deref(), &state);
            }
            Command::Speaker(id) => {
                state.speaker = Some(id);
                Chosen::write(remembered.as_deref(), &state);
            }
            Command::StreamAudio(audio) => {
                state.share_audio(audio);
                Chosen::write(remembered.as_deref(), &state);
            }
            Command::Camera(id) => {
                state.camera = Some(id);
                Chosen::write(remembered.as_deref(), &state);
            }
            #[cfg(feature = "matrix")]
            Command::LeaveStale => crate::matrix_voice::leave_stale(&calls.session).await,
            _ => {}
        }
        snapshots.send_replace(state.clone());
    }
}

/// glibc keeps the heap a call freed for reuse, 17-20 MiB in a fake Discord
/// call with the microphone on, so Icebreak would stay at its size in the call.
/// Return it once the call has finished freeing it: its audio threads and
/// connections close on their own after it ends, and a Discord call had freed
/// everything 2 s after leaving. Turning a camera off frees its picture
/// buffers the same way.
pub(crate) fn trim_after_call() {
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

/// One call, from joining until leaving, on the network the channel is from.
#[allow(
    unused_variables,
    reason = "a build without one of the networks leaves some unused"
)]
async fn join(
    calls: &Calls,
    id: String,
    state: &mut State,
    commands: &mut mpsc::UnboundedReceiver<Command>,
    snapshots: &watch::Sender<State>,
    remembered: Option<&Path>,
) -> Result<()> {
    #[cfg(feature = "discord")]
    if crate::network::Network::of(&id) == crate::network::Network::Discord {
        let discord = calls.discord.borrow().clone();
        return match (discord, crate::discord::parse_room(&id)) {
            (Some(discord), Some((guild, channel))) => {
                crate::discord_voice::call(
                    &discord, guild, channel, state, commands, snapshots, remembered,
                )
                .await
            }
            _ => Err(anyhow::anyhow!("Discord isn't linked on this device.")),
        };
    }
    #[cfg(feature = "matrix")]
    return crate::matrix_voice::call(&calls.session, id, state, commands, snapshots, remembered)
        .await;
    #[cfg(not(feature = "matrix"))]
    Err(anyhow::anyhow!(
        "This build of Icebreak has no Matrix voice."
    ))
}

/// The file in Icebreak's data folder that remembers the chosen devices.
pub const DEVICES: &str = "devices.toml";

/// The devices, stream quality and stream audio chosen on this machine,
/// kept beside its other local files.
#[derive(Default, serde::Deserialize, serde::Serialize)]
pub(crate) struct Chosen {
    microphone: Option<String>,
    speaker: Option<String>,
    #[serde(default)]
    camera: Option<String>,
    #[serde(default)]
    audio: ChosenAudio,
    #[serde(default)]
    quality: StreamQuality,
}

/// Keep Linux playback identities and Windows program names across restarts.
/// A window's id is valid only for the life of that window.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
enum ChosenAudio {
    Off,
    #[default]
    All,
    Application(String),
    Playback(Arc<PlaybackApp>),
}

impl ChosenAudio {
    fn of(state: &State) -> Self {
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
    fn restored(self) -> (StreamAudio, Option<String>) {
        match self {
            Self::Off => (StreamAudio::Off, None),
            Self::All => (StreamAudio::All, None),
            Self::Application(program) => (StreamAudio::All, Some(program)),
            Self::Playback(app) => (StreamAudio::Playback(app), None),
        }
    }
}

impl Chosen {
    pub(crate) fn read(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub(crate) fn write(path: Option<&Path>, state: &State) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_io::listing::device_id;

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
                gpu_high_quality: true,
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
        let before_gpu: StreamQuality =
            toml::from_str("resolution = \"p1080\"\nfps = 30\nhigh_quality = true\n").unwrap();
        assert!(before_gpu.high_quality && !before_gpu.gpu_high_quality);
        std::fs::write(&path, b"not = [toml").unwrap();
        assert!(Chosen::read(&path).speaker.is_none());
    }

    /// The worker saves the stream's audio as it's chosen, in a call or
    /// not, and the next start shares the same.
    #[cfg(all(feature = "discord", not(feature = "matrix")))]
    #[test]
    fn the_streams_audio_chosen_is_there_after_a_restart() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(DEVICES);
        let start = || {
            let calls = Calls {
                discord: watch::channel(None).1,
            };
            Controller::start_remembering(calls, Some(path.clone())).unwrap()
        };
        // Dropped, the worker ends once it has done what it was told.
        let stop = |voice: Controller| drop(voice);
        let voice = start();
        assert_eq!(voice.states.borrow().stream_audio, StreamAudio::All);
        assert!(voice.command(Command::StreamAudio(StreamAudio::Off)));
        stop(voice);
        let voice = start();
        assert_eq!(voice.states.borrow().stream_audio, StreamAudio::Off);
        assert!(voice.command(Command::StreamAudio(StreamAudio::All)));
        stop(voice);
        let voice = start();
        assert_eq!(voice.states.borrow().stream_audio, StreamAudio::All);
        stop(voice);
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
