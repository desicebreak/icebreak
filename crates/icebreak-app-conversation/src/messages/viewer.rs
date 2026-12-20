//! Playing a message's media and the image viewer.

use super::*;
use icebreak_model::chat::{Delivery, VoicePlayback};

#[doc(hidden)]
pub trait MessagesViewerActions {
    #[cfg_attr(
        not(feature = "plugins"),
        allow(
            clippy::needless_pass_by_ref_mut,
            reason = "a plugin is told the video started"
        )
    )]
    fn play_video(&mut self, item: String, index: usize, _: (u32, u32)) -> Vec<Effect>;
    /// Plays a voice message, from where it paused, or pauses it while it
    /// plays. The button changes at once; the backend's
    /// [`MediaEvent::VoiceMessage`] follows.
    fn toggle_voice_message(&mut self, item: String) -> Vec<Effect>;
    /// Moves a voice message `fraction` of the way through, from 0 to 1, as
    /// its waveform is clicked or dragged: the one playing or paused goes on
    /// from there as it was, and another waits there paused in its place, as
    /// in Discord. Its waveform and time follow at once; the backend's
    /// [`MediaEvent::VoiceMessage`] follows.
    fn move_voice_message(&mut self, item: String, fraction: f32) -> Vec<Effect>;
    /// Plays the voice message playing, if one is, as fast and loud as now
    /// chosen.
    fn tune_voice_message(&self) -> Vec<Effect>;
    fn view_image(&mut self, item: String, index: usize) -> Vec<Effect>;
    fn step_image(&mut self, step: isize) -> Vec<Effect>;
    fn earlier(&mut self) -> Vec<Effect>;
    fn queue_action(
        &self,
        item: String,
        command: impl FnOnce(String, String) -> Command,
    ) -> Vec<Effect>;
    fn update_sample(&mut self, room: &str, item: &str, change: impl FnOnce(&mut ChatMessage));
    /// Downloads the viewer's image at viewing size, unless it has it or is
    /// getting it. The preview shows until it arrives.
    fn load_image(&mut self) -> Vec<Effect>;
}
impl MessagesViewerActions for Application {
    #[cfg_attr(
        not(feature = "plugins"),
        allow(
            clippy::needless_pass_by_ref_mut,
            reason = "a plugin is told the video started"
        )
    )]
    fn play_video(
        &mut self,
        item: String,
        index: usize,
        (width, height): (u32, u32),
    ) -> Vec<Effect> {
        let video = self
            .state
            .message(&item)
            .and_then(|message| message.attachments.get(index))
            .is_some_and(|attachment| attachment.video || attachment.audio);
        let Some(room) = self.state.room_of(&item).cloned().filter(|_| video) else {
            return vec![];
        };
        #[cfg(feature = "plugins")]
        {
            let audio = self
                .state
                .message(&item)
                .and_then(|message| message.attachments.get(index))
                .is_some_and(|attachment| attachment.audio && !attachment.video);
            self.tap_plugins_media_open(if audio { "audio" } else { "video" }, &item, index);
        }
        vec![Effect::Backend(Command::Media(MediaCommand::PlayVideo {
            room,
            item,
            index,
            width,
            height,
            speakers: self.state.voice.speaker.clone(),
        }))]
    }

    fn toggle_voice_message(&mut self, item: String) -> Vec<Effect> {
        let voice = self
            .state
            .message(&item)
            .is_some_and(|message| message.voice.is_some());
        let Some(room) = self.state.room_of(&item).cloned().filter(|_| voice) else {
            return vec![];
        };
        let playback = &mut self.state.voice_message;
        if let Some(playing) = playback
            .as_mut()
            .filter(|playing| playing.item == item && playing.playing)
        {
            playing.playing = false;
            return vec![Effect::Backend(Command::Media(
                MediaCommand::PauseVoiceMessage,
            ))];
        }
        // Where it paused, when it's this one.
        let paused = playback
            .as_ref()
            .filter(|paused| paused.item == item && paused.error.is_none())
            .map(|paused| paused.position_ms);
        *playback = Some(VoicePlayback {
            room: room.clone(),
            item: item.clone(),
            loading: paused.is_none(),
            playing: true,
            position_ms: paused.unwrap_or(0),
            error: None,
        });
        #[cfg_attr(
            not(feature = "plugins"),
            allow(unused_mut, reason = "only a plugin sets the speed")
        )]
        let mut tuning = self.state.voice_tuning;
        // A plugin may play voice messages at a speed of its own.
        #[cfg(feature = "plugins")]
        {
            if paused.is_none() {
                self.tap_plugins_media_open("voice", &item, 0);
            }
            if let Some(speed) = self.tap_plugin_media().voice_speed {
                tuning.speed = speed;
            }
        }
        vec![Effect::Backend(Command::Media(
            MediaCommand::PlayVoiceMessage {
                room,
                item,
                speakers: self.state.voice.speaker.clone(),
                tuning,
            },
        ))]
    }

    fn move_voice_message(&mut self, item: String, fraction: f32) -> Vec<Effect> {
        let Some(duration) = self
            .state
            .message(&item)
            .and_then(|message| message.voice.as_ref())
            .map(|voice| voice.duration_ms)
        else {
            return vec![];
        };
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        let at_ms = (f64::from(fraction.clamp(0.0, 1.0)) * duration as f64) as u64;
        let playback = &mut self.state.voice_message;
        match playback
            .as_mut()
            .filter(|shown| shown.item == item && shown.error.is_none())
        {
            Some(shown) => shown.position_ms = at_ms,
            None => {
                *playback = Some(VoicePlayback {
                    room: room.clone(),
                    item: item.clone(),
                    loading: true,
                    playing: false,
                    position_ms: at_ms,
                    error: None,
                });
            }
        }
        vec![Effect::Backend(Command::Media(
            MediaCommand::MoveVoiceMessage {
                room,
                item,
                at_ms,
                speakers: self.state.voice.speaker.clone(),
                tuning: self.state.voice_tuning,
            },
        ))]
    }

    fn tune_voice_message(&self) -> Vec<Effect> {
        match &self.state.voice_message {
            Some(_) => vec![Effect::Backend(Command::Media(
                MediaCommand::TuneVoiceMessage(self.state.voice_tuning),
            ))],
            None => vec![],
        }
    }

    fn view_image(&mut self, item: String, index: usize) -> Vec<Effect> {
        let Some(message) = self.state.message(&item) else {
            return vec![];
        };
        if !message
            .attachments
            .get(index)
            .is_some_and(|file| file.image)
        {
            return vec![];
        }
        let attachments = message
            .attachments
            .iter()
            .map(|file| ViewedAttachment {
                name: file.name.clone(),
                size: file.size,
                image: file.image,
                url: attachment_address(file).map(str::to_owned),
            })
            .collect();
        self.viewer_request = self.viewer_request.wrapping_add(1);
        #[cfg(feature = "plugins")]
        self.tap_plugins_media_open("image", &item, index);
        self.state.viewer = Some(Viewer {
            item,
            request: self.viewer_request,
            attachments,
            index,
            pictures: HashMap::new(),
        });
        self.load_image()
    }

    fn step_image(&mut self, step: isize) -> Vec<Effect> {
        let Some(viewer) = &self.state.viewer else {
            return vec![];
        };
        let images: Vec<usize> = self
            .state
            .message(&viewer.item)
            .into_iter()
            .flat_map(|message| message.attachments.iter().enumerate())
            .filter(|(_, attachment)| attachment.image)
            .map(|(index, _)| index)
            .collect();
        let Some(at) = images.iter().position(|index| *index == viewer.index) else {
            return vec![];
        };
        let next = images[(at as isize + step).rem_euclid(images.len() as isize) as usize];
        if let Some(viewer) = &mut self.state.viewer {
            viewer.index = next;
        }
        self.load_image()
    }

    fn earlier(&mut self) -> Vec<Effect> {
        // A window on its way has its own start.
        if self.state.preview
            || self.state.busy
            || !self.state.room_ready
            || self.focusing
            || self.state.loading_history
            || self.state.history_start
            || !self.state.shows_text()
        {
            return vec![];
        }
        self.state.loading_history = true;
        self.state.history_failed = false;
        vec![Effect::Backend(Command::Room(RoomCommand::Earlier(
            self.state.selected.clone().expect("selected room exists"),
        )))]
    }

    fn queue_action(
        &self,
        item: String,
        command: impl FnOnce(String, String) -> Command,
    ) -> Vec<Effect> {
        if self.state.preview
            || !self
                .state
                .message(&item)
                .is_some_and(|message| message.delivery != Delivery::Sent)
        {
            return vec![];
        }
        let Some(room) = self.state.room_of(&item).cloned() else {
            return vec![];
        };
        vec![Effect::Backend(command(room, item))]
    }

    fn update_sample(&mut self, room: &str, item: &str, change: impl FnOnce(&mut ChatMessage)) {
        if let Some(messages) = self.samples.get_mut(room)
            && let Some(message) = messages.iter_mut().find(|message| message.item == item)
        {
            change(Arc::make_mut(message));
            self.state.messages = Arc::new(messages.clone());
        }
    }

    fn load_image(&mut self) -> Vec<Effect> {
        let Some(room) = self
            .state
            .viewer
            .as_ref()
            .and_then(|viewer| self.state.room_of(&viewer.item))
            .cloned()
        else {
            return vec![];
        };
        let Some(viewer) = &mut self.state.viewer else {
            return vec![];
        };
        if self.state.preview || viewer.pictures.contains_key(&viewer.index) {
            return vec![];
        }
        viewer.pictures.insert(viewer.index, None);
        vec![Effect::Backend(Command::Media(MediaCommand::ViewImage {
            request: viewer.request,
            room,
            item: viewer.item.clone(),
            index: viewer.index,
        }))]
    }
}
