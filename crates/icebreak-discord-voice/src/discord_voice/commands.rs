//! The user's commands during a call, and the call's own sound and camera:
//! muting and deafening, the devices, and filming.

use anyhow::Result;
use icebreak_discord_voice_net::voice::{Microphone, Track};

use super::{
    LOG,
    session::{CallSession, Flow},
    watching::Watch,
};
use crate::{
    discord_audio::{self, Capture, Hearing, Speakers},
    discord_video::Filming,
};
use icebreak_media::{
    camera::Camera,
    voice_devices::{Chosen, devices},
};
use icebreak_model::voice::{CameraPhase, Command, State, said};

impl CallSession<'_> {
    /// Does what the user asked, then tells Discord and the UI how the call
    /// is now, unless nothing either sees changed.
    pub(super) fn on_command(&mut self, command: Option<Command>) -> Flow {
        match command {
            None | Some(Command::Leave) => return Flow::Leave,
            Some(Command::Join(_)) => {
                self.state.error =
                    Some("Leave your current voice channel before joining another.".into());
            }
            Some(Command::Mute(true)) => {
                self.capture = None;
                self.state.muted = true;
                self.state.unmute_on_undeafen = false;
            }
            Some(command @ (Command::Mute(false) | Command::Deafen(false))) => {
                self.undeafen(&command);
            }
            Some(command @ (Command::Deafen(true) | Command::DeafenUnmuted)) => {
                // The user's own mute stays as it was beneath the deafening, as in Discord's client.
                self.state.unmute_on_undeafen |=
                    !self.state.muted || matches!(command, Command::DeafenUnmuted);
                self.capture = None;
                self.state.muted = true;
                self.state.deafened = true;
                self.hearing.set_deafened(true);
                Watch::hear(&mut self.watches, false);
            }
            Some(Command::Devices) => {
                let _ = devices(self.state);
            }
            Some(Command::Microphone(id)) => self.switch_microphone(id),
            Some(Command::Speaker(id)) => self.switch_speakers(id),
            Some(Command::Camera(id)) => {
                if let Some(filming) = &mut self.filming {
                    self.opening = Some(Box::pin(filming.open(Some(&id))));
                }
                self.state.camera = Some(id);
                Chosen::write(self.remembered, self.state);
            }
            Some(Command::Video(true)) => {
                if self.filming.is_none() {
                    let started = self.filming.insert(Filming::start(&mut self.call));
                    self.opening = Some(Box::pin(started.open(self.state.camera.as_deref())));
                    self.state.camera_phase = CameraPhase::Starting;
                    self.state.error = None;
                }
            }
            Some(Command::Video(false)) => {
                self.opening = None;
                if let Some(stopped) = self.filming.take() {
                    stopped.stop(&mut self.call);
                    icebreak_media::voice_devices::trim_after_call();
                }
                self.state.camera_phase = CameraPhase::Off;
            }
            Some(Command::StreamAudio(audio)) => self.stream_audio(audio),
            Some(command @ (Command::StreamResolution(_) | Command::StreamFps(_))) => {
                if !self.stream_quality(command) {
                    return Flow::Continue;
                }
            }
            Some(Command::GoLive {
                quality,
                effective_resolution,
            }) => self.go_live(quality, effective_resolution),
            // Not while the first dialog is open, which would open another.
            Some(Command::SwitchLive) => self.switch_live(),
            Some(Command::StopLive) => self.stop_live(),
            Some(Command::Watch(user)) => self.watch(user),
            Some(Command::StopWatching(user)) => self.stop_watching(&user),
            // Played here at once, as Discord's client does, which leaves
            // out the effect Discord sends back.
            Some(Command::Soundboard(id)) => {
                self.send_sound(&id);
                return Flow::Continue;
            }
            // Heard here only; Discord never hears of it.
            Some(Command::PreviewSound(id)) => {
                self.preview_sound(&id);
                return Flow::Continue;
            }
            Some(Command::FavoriteSound(id, favorite)) => {
                self.favorite_sound(&id, favorite);
                return Flow::Continue;
            }
            Some(Command::LeaveStale) => {}
        }
        self.tell_discord();
        self.send_state();
        Flow::Continue
    }

    /// Unmutes or undeafens. Unmuting while deafened means wanting to talk,
    /// which needs hearing too. Undeafening unmutes only one who wasn't
    /// muted when deafening.
    fn undeafen(&mut self, command: &Command) {
        let unmute = std::mem::take(&mut self.state.unmute_on_undeafen)
            || matches!(command, Command::Mute(false));
        if self.state.deafened {
            self.state.deafened = false;
            self.hearing.set_deafened(false);
            Watch::hear(&mut self.watches, true);
        }
        if unmute {
            match self.open_microphone() {
                Ok(opened) => {
                    self.capture = Some(opened);
                    self.state.muted = false;
                    self.state.error = None;
                }
                Err(error) => {
                    self.state.muted = true;
                    self.state.error = Some(said(
                        &error.to_string(),
                        "Could not open your microphone. Check permissions or choose another device.",
                        "Your microphone isn't connected. Choose another in Voice settings.",
                    ));
                }
            }
        }
    }

    fn switch_microphone(&mut self, id: String) {
        self.state.microphone = Some(id);
        Chosen::write(self.remembered, self.state);
        if self.capture.take().is_some() {
            match self.open_microphone() {
                Ok(opened) => self.capture = Some(opened),
                Err(_) => {
                    self.state.muted = true;
                    self.state.error = Some(
                        "Could not switch microphone. Refresh devices and choose another.".into(),
                    );
                }
            }
        }
    }

    fn switch_speakers(&mut self, id: String) {
        self.state.speaker = Some(id);
        Chosen::write(self.remembered, self.state);
        self.speakers = None;
        match open_discord_speakers(self.state, &self.played, &self.hearing) {
            Ok(opened) => self.speakers = Some(opened),
            Err(_) => {
                self.state.error =
                    Some("Could not switch speakers. Refresh devices and choose another.".into());
            }
        }
    }

    fn open_microphone(&self) -> Result<Capture> {
        open_discord_microphone(
            self.state,
            &self.reverse,
            &self.microphone,
            &self.track,
            &self.microphone_thread,
        )
    }

    /// The camera opened, or couldn't.
    pub(super) fn on_camera(&mut self, result: Result<Camera>) {
        self.opening = None;
        match (result, self.filming.as_mut()) {
            (Ok(camera), Some(going)) => {
                going.opened(camera);
                self.state.camera_phase = CameraPhase::On;
            }
            (Ok(_), None) => {}
            (Err(error), _) => {
                if let Some(stopped) = self.filming.take() {
                    stopped.stop(&mut self.call);
                }
                self.state.camera_phase = CameraPhase::Off;
                self.state.error = Some(said(
                    &error.to_string(),
                    "Could not start your camera.",
                    "No camera found. Connect one and try again.",
                ));
            }
        }
        self.tell_discord();
        self.send_state();
    }
}

/// Opens the chosen speakers, or the system default if they're gone.
pub(super) fn open_discord_speakers(
    state: &State,
    played: &std::sync::mpsc::SyncSender<Vec<i16>>,
    hearing: &Hearing,
) -> Result<Speakers> {
    let (speakers, output) = match discord_audio::speakers(state.speaker.as_deref(), played.clone())
    {
        Ok(opened) => opened,
        Err(error) if state.speaker.is_some() => {
            tracing::warn!(target: LOG, %error, "using the default speakers");
            discord_audio::speakers(None, played.clone())?
        }
        Err(error) => return Err(error),
    };
    hearing.set_output(Some(output));
    Ok(speakers)
}

/// Opens the chosen microphone, or the system default if it's gone.
fn open_discord_microphone(
    state: &State,
    reverse: &discord_audio::Reverse,
    microphone: &Microphone,
    track: &Track,
    thread: &discord_audio::MicrophoneThread,
) -> Result<Capture> {
    let open = |id: Option<&str>| {
        discord_audio::capture(
            thread,
            id,
            reverse.clone(),
            microphone.clone(),
            track.clone(),
        )
    };
    match open(state.microphone.as_deref()) {
        Ok(capture) => Ok(capture),
        Err(error) if state.microphone.is_some() => {
            tracing::warn!(target: LOG, %error, "using the default microphone");
            open(None)
        }
        Err(error) => Err(error),
    }
}
