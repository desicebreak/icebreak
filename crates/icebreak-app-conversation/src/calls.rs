//! Joining and switching calls, and answering them, and the sounds they make.

use crate::prelude::*;
use crate::*;
use icebreak_audio::sounds::Sound;
use icebreak_media::voice_devices::ShareAudio;
use icebreak_model::voice::{CameraPhase, Participant, Sharing, State, Watching};

#[doc(hidden)]
pub trait CallsActions {
    fn request_join_voice(&mut self, id: String) -> Vec<Effect>;
    /// Joins a room's call and, once it is connected, turns the camera on,
    /// as Discord's video call button does; in a call already, only the
    /// camera goes on.
    fn request_video_call(&mut self, id: String) -> Vec<Effect>;
    /// Turns the camera on for the call [`AppState::pending_camera`] waits
    /// for, once it connects.
    fn film_when_connected(&mut self) -> Vec<Effect>;
    fn accept_call(&mut self, id: String) -> Vec<Effect>;
    fn confirm_voice_switch(&mut self) -> Vec<Effect>;
    /// Someone in a voice channel's list was clicked: shows the channel,
    /// and watches them if they share their screen. Watching from outside
    /// the call joins it once asked, as [`AppState::switch_voice`] does, and
    /// [`Self::watch_when_connected`] then watches.
    fn show_voice_person(&mut self, room: String, user: String) -> Vec<Effect>;
    /// Watches the stream [`AppState::pending_watch`] waits for, once its
    /// call is connected and they show sharing in it.
    fn watch_when_connected(&mut self) -> Vec<Effect>;
    /// Watches `user`'s stream as Discord's client does (`STREAM_WATCH`'s
    /// `allowMultiple`): while none or one other is watched, in place of
    /// it; `alongside` those watched, or while two or more are, beside
    /// them.
    fn watch(&mut self, user: String, alongside: bool) -> Vec<Effect>;
    /// The person leaves the call, by its button or a plugin's
    /// `voice.leave`, as Discord's `disconnect()`: the plugins with
    /// `voice_pre_leave` are asked first, and it closes once they answered.
    fn leave_voice(&mut self) -> Vec<Effect>;
    /// A call command, with the sound of muting or deafening in a call.
    fn voice_command(&mut self, command: icebreak_model::voice::Command) -> Vec<Effect>;
    fn voice_command_quietly(&mut self, command: icebreak_model::voice::Command) -> Vec<Effect>;
}

fn same_participants(before: &[Participant], after: &[Participant]) -> bool {
    before.len() == after.len()
        && before.iter().zip(after).all(|(a, b)| {
            a.id == b.id
                && a.local == b.local
                && a.connected == b.connected
                && a.streaming == b.streaming
        })
}

fn same_sharing(before: Option<&Sharing>, after: Option<&Sharing>) -> bool {
    match (before, after) {
        (None, None) => true,
        (Some(a), Some(b)) => a.viewers == b.viewers,
        _ => false,
    }
}

fn same_watching(before: &[Watching], after: &[Watching]) -> bool {
    before.len() == after.len()
        && before
            .iter()
            .zip(after)
            .all(|(a, b)| a.user == b.user && a.viewers == b.viewers)
}

/// The sound a change in the call makes: this account joining or leaving it,
/// or, while it's there, someone else connecting or going, or starting or
/// stopping a stream. People arriving together make one sound. Reconnecting makes none,
/// and nor do those a DM call is still ringing, until they answer.
pub fn call_sounds(before: &State, after: &State) -> Vec<Effect> {
    let participants_same = same_participants(&before.participants, &after.participants);
    let viewers_same = same_sharing(before.sharing.as_ref(), after.sharing.as_ref())
        && same_watching(&before.watching, &after.watching);
    if before.phase == after.phase && before.room == after.room && participants_same && viewers_same
    {
        return Vec::new();
    }
    let here = |state: &State| matches!(state.phase, Phase::Connected | Phase::Reconnecting);
    fn others(state: &State) -> HashSet<&str> {
        state
            .participants
            .iter()
            .filter(|person| !person.local && person.connected)
            .map(|person| person.id.as_str())
            .collect()
    }
    let sound =
        if after.phase == Phase::Connected && (!here(before) || before.room != after.room) {
            Some(Sound::Join)
        } else if here(before) && !here(after) {
            Some(Sound::Leave)
        } else if before.phase == Phase::Connected
            && after.phase == Phase::Connected
            && !participants_same
        {
            let (before, after) = (others(before), others(after));
            if !after.is_subset(&before) {
                Some(Sound::Join)
            } else if !before.is_subset(&after) {
                Some(Sound::Leave)
            } else {
                None
            }
        } else {
            None
        }
        .or_else(|| {
            (!participants_same)
                .then(|| stream_sound(before, after))
                .flatten()
        })
        .or_else(|| {
            (!viewers_same || !participants_same)
                .then(|| viewer_sound(before, after))
                .flatten()
        });
    sound.map(Effect::Sound).into_iter().collect()
}

/// Someone else already in the call going live, or ending their stream.
/// Those streaming as this account arrives, or as they arrive, make only the
/// sound of joining, and those leaving mid-stream the sound of leaving, which
/// come first.
fn stream_sound(before: &State, after: &State) -> Option<Sound> {
    if before.phase != Phase::Connected
        || after.phase != Phase::Connected
        || before.room != after.room
    {
        return None;
    }
    fn streaming(state: &State) -> HashSet<&str> {
        state
            .participants
            .iter()
            .filter(|person| !person.local && person.connected && person.streaming)
            .map(|person| person.id.as_str())
            .collect()
    }
    let (before, after) = (streaming(before), streaming(after));
    if !after.is_subset(&before) {
        Some(Sound::StreamStart)
    } else if !before.is_subset(&after) {
        Some(Sound::StreamStop)
    } else {
        None
    }
}

/// Someone else starting or stopping watching this account's stream, or the
/// one it watches, while that stream goes on.
fn viewer_sound(before: &State, after: &State) -> Option<Sound> {
    if before.sharing.is_none()
        && after.sharing.is_none()
        && before.watching.is_empty()
        && after.watching.is_empty()
    {
        return None;
    }
    let me = after
        .participants
        .iter()
        .find(|person| person.local)
        .map(|person| person.id.as_str());
    // Each viewer by the stream they watch: this account's, as none, or the
    // streamer's id.
    fn viewers<'a>(state: &'a State, me: Option<&str>) -> HashSet<(Option<&'a str>, &'a str)> {
        let mine = state
            .sharing
            .iter()
            .flat_map(|sharing| sharing.viewers.iter().map(|viewer| (None, viewer.as_str())));
        let watched = state.watching.iter().flat_map(|watching| {
            watching
                .viewers
                .iter()
                .map(|viewer| (Some(watching.user.as_str()), viewer.as_str()))
        });
        mine.chain(watched)
            .filter(|&(_, viewer)| Some(viewer) != me)
            .collect()
    }
    fn streams(state: &State) -> HashSet<Option<&str>> {
        let mine = state.sharing.as_ref().map(|_| None);
        let watched = state
            .watching
            .iter()
            .map(|watching| Some(watching.user.as_str()));
        mine.into_iter().chain(watched).collect()
    }
    let lasting = streams(before);
    let lasting: HashSet<Option<&str>> = lasting.intersection(&streams(after)).copied().collect();
    if lasting.is_empty() {
        return None;
    }
    let (before, after) = (viewers(before, me), viewers(after, me));
    let changed = |from: &HashSet<(Option<&str>, &str)>, to: &HashSet<(Option<&str>, &str)>| {
        from.difference(to)
            .any(|(stream, _)| lasting.contains(stream))
    };
    if changed(&after, &before) {
        Some(Sound::ViewerJoin)
    } else if changed(&before, &after) {
        Some(Sound::ViewerLeave)
    } else {
        None
    }
}
impl CallsActions for Application {
    fn request_join_voice(&mut self, id: String) -> Vec<Effect> {
        if !self.state.can_join_voice(&id) {
            return vec![];
        }
        if self.state.voice.active() {
            if self.state.voice.room.as_ref() != Some(&id) {
                self.state.switch_voice = Some(id);
            }
            vec![]
        } else {
            self.voice_command(icebreak_model::voice::Command::Join(id))
        }
    }

    fn request_video_call(&mut self, id: String) -> Vec<Effect> {
        if !self.state.can_join_voice(&id) {
            return vec![];
        }
        if self.state.voice.active() && self.state.voice.room.as_ref() == Some(&id) {
            if self.state.voice.camera_phase == CameraPhase::Off {
                return self.voice_command(icebreak_model::voice::Command::Video(true));
            }
            return vec![];
        }
        self.state.pending_camera = Some(id.clone());
        self.request_join_voice(id)
    }

    fn film_when_connected(&mut self) -> Vec<Effect> {
        let voice = &self.state.voice;
        let ready = self.state.pending_camera.as_ref().is_some_and(|room| {
            voice.phase == Phase::Connected && voice.room.as_ref() == Some(room)
        });
        if ready {
            self.state.pending_camera = None;
            return self.voice_command(icebreak_model::voice::Command::Video(true));
        }
        vec![]
    }

    fn accept_call(&mut self, id: String) -> Vec<Effect> {
        if !self.state.can_join_voice(&id) {
            return vec![];
        }
        // What's on screen stays, as in Discord's client: the call shows in
        // the voice dock, and the DM opens from there or from its row.
        let mut effects = vec![];
        if self.state.voice.room.as_ref() != Some(&id) || !self.state.voice.active() {
            if self.state.voice.active() {
                effects.extend(self.voice_command(icebreak_model::voice::Command::Leave));
            }
            effects.extend(self.voice_command(icebreak_model::voice::Command::Join(id)));
        }
        effects
    }

    fn confirm_voice_switch(&mut self) -> Vec<Effect> {
        let Some(id) = self.state.switch_voice.take() else {
            return vec![];
        };
        if !self.state.can_join_voice(&id) {
            self.state.pending_watch = None;
            return vec![];
        }
        // Leaving the call it's in keeps the stream it switches to watch.
        let watch = self.state.pending_watch.take();
        let mut effects = if self.state.voice.active() {
            self.voice_command(icebreak_model::voice::Command::Leave)
        } else {
            vec![]
        };
        self.state.pending_watch = watch;
        effects.extend(self.voice_command(icebreak_model::voice::Command::Join(id)));
        effects.extend(self.watch_when_connected());
        effects
    }

    fn show_voice_person(&mut self, room: String, user: String) -> Vec<Effect> {
        let voice = &self.state.voice;
        let here = voice.active() && voice.room.as_ref() == Some(&room);
        let call = voice
            .participants
            .iter()
            .find(|person| here && person.id == user);
        let listed = self
            .state
            .rooms
            .iter()
            .find(|listed| listed.id == room)
            .and_then(|listed| listed.people.iter().find(|person| person.id == user));
        let me = call.is_some_and(|person| person.local)
            || self.state.discord().user.as_ref() == Some(&user);
        let streaming = call.is_some_and(|person| person.streaming)
            || listed.is_some_and(|person| person.streaming);
        let mut effects = self.dispatch(Action::Open(room.clone()));
        if me || !streaming || self.state.selected.as_ref() != Some(&room) {
            return effects;
        }
        if here {
            self.state.pending_watch = Some((room, user));
            effects.extend(self.watch_when_connected());
        } else if self.state.can_join_voice(&room) {
            self.state.switch_voice = Some(room.clone());
            self.state.pending_watch = Some((room, user));
        }
        effects
    }

    fn watch_when_connected(&mut self) -> Vec<Effect> {
        let voice = &self.state.voice;
        let ready = self
            .state
            .pending_watch
            .as_ref()
            .is_some_and(|(room, user)| {
                voice.phase == Phase::Connected
                    && voice.room.as_ref() == Some(room)
                    && voice
                        .participants
                        .iter()
                        .any(|person| &person.id == user && person.streaming)
            });
        match self.state.pending_watch.take_if(|_| ready) {
            Some((_, user)) => self.watch(user, false),
            None => vec![],
        }
    }

    fn watch(&mut self, user: String, alongside: bool) -> Vec<Effect> {
        let watching = &self.state.voice.watching;
        let mut commands: Vec<icebreak_model::voice::Command> = if alongside || watching.len() >= 2
        {
            Vec::new()
        } else {
            watching
                .iter()
                .filter(|watching| watching.user != user)
                .map(|watching| icebreak_model::voice::Command::StopWatching(watching.user.clone()))
                .collect()
        };
        commands.push(icebreak_model::voice::Command::Watch(user));
        commands
            .into_iter()
            .flat_map(|command| self.voice_command(command))
            .collect()
    }

    fn leave_voice(&mut self) -> Vec<Effect> {
        #[cfg(feature = "plugins")]
        if let Some(effects) = self.tap_plugins_hold_leave() {
            return effects;
        }
        self.voice_command(icebreak_model::voice::Command::Leave)
    }

    fn voice_command(&mut self, command: icebreak_model::voice::Command) -> Vec<Effect> {
        let connected = self.state.voice.phase == Phase::Connected;
        let sound = match &command {
            _ if !connected => None,
            icebreak_model::voice::Command::Deafen(true)
            | icebreak_model::voice::Command::DeafenUnmuted => Some(Sound::Deafen),
            // Unmuting undeafens too.
            icebreak_model::voice::Command::Deafen(false)
            | icebreak_model::voice::Command::Mute(false)
                if self.state.voice.deafened =>
            {
                Some(Sound::Undeafen)
            }
            icebreak_model::voice::Command::Mute(true) => Some(Sound::Mute),
            icebreak_model::voice::Command::Mute(false) => Some(Sound::Unmute),
            _ => None,
        };
        let mut effects = self.voice_command_quietly(command);
        effects.extend(sound.map(Effect::Sound));
        effects
    }

    fn voice_command_quietly(&mut self, command: icebreak_model::voice::Command) -> Vec<Effect> {
        if matches!(command, icebreak_model::voice::Command::Leave) {
            self.state.switch_voice = None;
            self.state.pending_watch = None;
            self.state.pending_camera = None;
        }
        if !self.state.preview {
            return vec![Effect::Backend(Command::Voice(command))];
        }
        let before = self.state.voice.clone();
        match command {
            icebreak_model::voice::Command::Join(id) => {
                if let Some(room) = self
                    .state
                    .rooms
                    .iter()
                    .find(|room| room.id == id && room.voice)
                {
                    self.state.voice = State {
                        phase: Phase::Connected,
                        room: Some(id),
                        name: room.name.clone(),
                        participants: vec![Participant {
                            id: "preview-you".into(),
                            user: "You".into(),
                            person: "preview-you".into(),
                            local: true,
                            muted: true,
                            deafened: false,
                            server_muted: false,
                            speaking_blocked: false,
                            server_deafened: false,
                            speaking: false,
                            connected: true,
                            problem: None,
                            avatar: None,
                            streaming: false,
                            video: None,
                        }],
                        // No camera or screen capture on a phone yet.
                        can_film: !cfg!(any(target_os = "android", target_os = "ios")),
                        ..self.preview_voice()
                    };
                }
            }
            icebreak_model::voice::Command::Leave => {
                let filming = self.state.voice.camera_phase != CameraPhase::Off;
                self.state.voice = self.preview_voice();
                if filming {
                    let mut effects = call_sounds(&before, &self.state.voice);
                    effects.push(Effect::PreviewCamera(None));
                    return effects;
                }
            }
            icebreak_model::voice::Command::Video(on) if self.state.voice.active() => {
                let feed = on.then(icebreak_model::picture::Feed::new);
                for person in &mut self.state.voice.participants {
                    if person.local {
                        person.video.clone_from(&feed);
                    }
                }
                self.state.voice.camera_phase = if on {
                    CameraPhase::On
                } else {
                    CameraPhase::Off
                };
                let camera = self.state.voice.camera.clone();
                return vec![Effect::PreviewCamera(feed.map(|feed| (camera, feed)))];
            }
            icebreak_model::voice::Command::Devices => return vec![Effect::ListDevices],
            icebreak_model::voice::Command::Microphone(id) => {
                self.state.voice.microphone = Some(id);
            }
            icebreak_model::voice::Command::Speaker(id) => self.state.voice.speaker = Some(id),
            icebreak_model::voice::Command::Camera(id) => self.state.voice.camera = Some(id),
            icebreak_model::voice::Command::StreamAudio(audio) => {
                self.state.voice.share_audio(audio);
            }
            icebreak_model::voice::Command::Mute(muted) => {
                if !muted {
                    self.state.voice.deafened = false;
                }
                self.state.voice.muted = muted;
                self.state.voice.unmute_on_undeafen = false;
            }
            icebreak_model::voice::Command::Deafen(false) => {
                let voice = &mut self.state.voice;
                voice.deafened = false;
                // The user's own mute is as it was before deafening.
                if std::mem::take(&mut voice.unmute_on_undeafen) {
                    voice.muted = false;
                }
            }
            command @ (icebreak_model::voice::Command::Deafen(true)
            | icebreak_model::voice::Command::DeafenUnmuted) => {
                let voice = &mut self.state.voice;
                voice.unmute_on_undeafen |= !voice.muted
                    || matches!(command, icebreak_model::voice::Command::DeafenUnmuted);
                voice.deafened = true;
                voice.muted = true;
            }
            _ => {}
        }
        for participant in &mut self.state.voice.participants {
            participant.muted = self.state.voice.muted;
        }
        call_sounds(&before, &self.state.voice)
    }
}
