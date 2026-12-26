use icebreak_text::i18n::tr;

use super::*;

impl Chat {
    pub(super) fn stop_video(&mut self, events: &UnboundedSender<Event>) {
        if self.video.take().is_some() {
            let _ = events.send(Event::Media(MediaEvent::Video(None)));
        }
    }

    pub(super) fn stop_voice_message(&mut self, events: &UnboundedSender<Event>) {
        if self.voice_message.take().is_some() {
            let _ = events.send(Event::Media(MediaEvent::VoiceMessage(None)));
        }
    }

    /// Plays a voice message on from where it paused, or from the start in
    /// place of any other once its recording downloads. With `moved_to`, it
    /// moves there instead, playing or paused as it was, or in place of any
    /// other waits there paused.
    pub(super) fn play_voice_message(
        &mut self,
        room: String,
        item: String,
        speakers: Option<String>,
        tuning: icebreak_model::chat::VoiceTuning,
        moved_to: Option<u64>,
        events: &UnboundedSender<Event>,
    ) {
        if let Some(player) = self
            .voice_message
            .as_mut()
            .filter(|player| player.playback.room == room && player.playback.item == item)
        {
            player.tune(tuning);
            match moved_to {
                Some(at) => player.move_to(at),
                None => player.set_playing(true),
            }
            let _ = events.send(Event::Media(MediaEvent::VoiceMessage(Some(
                player.playback.clone(),
            ))));
            return;
        }
        self.voice_message = None;
        let url = self
            .channels
            .shown_mut(&room)
            .and_then(|channel| channel.attachment(&item, 0))
            .map(|recording| recording.url.clone());
        let playback = VoicePlayback {
            room,
            item,
            ..Default::default()
        };
        let Some(url) = url else {
            let _ = events.send(Event::Media(MediaEvent::VoiceMessage(Some(
                VoicePlayback {
                    error: Some("This voice message is no longer available.".into()),
                    ..playback
                },
            ))));
            return;
        };
        let discord = self.discord.clone();
        let player = icebreak_discord_voice::voice_message::Player::start(
            playback,
            speakers,
            tuning,
            moved_to,
            async move { discord.download_wanted(&url, MAX_VOICE_MESSAGE_BYTES).await },
        );
        let _ = events.send(Event::Media(MediaEvent::VoiceMessage(Some(
            player.playback.clone(),
        ))));
        self.voice_message = Some(player);
    }

    /// Plays an attachment's video in place of its poster, or a sound
    /// file in its card, as it downloads, in place of any other.
    pub(super) fn play_video(
        &mut self,
        room: String,
        item: String,
        index: usize,
        frame: (u32, u32),
        speakers: Option<String>,
        events: &UnboundedSender<Event>,
    ) {
        self.video = None;
        let mut video = Video {
            room,
            item,
            index,
            audio: false,
            frames: None,
            played_ms: None,
            duration_ms: None,
            size: None,
            loading: true,
            playing: true,
            ended: false,
            sound: false,
            muted: self.video_sound.1,
            volume: self.video_sound.0,
            error: None,
        };
        // A sound file plays from the file itself, as a video does.
        let found = self
            .channels
            .shown_mut(&video.room)
            .and_then(|channel| channel.attachment(&video.item, index))
            .and_then(|attachment| {
                let url = match &attachment.video_url {
                    Some(url) => url.clone(),
                    None if attachment.audio => attachment.url.to_string(),
                    None => return None,
                };
                Some((url, attachment.size, attachment.audio))
            });
        let Some((url, size, audio)) = found else {
            video.loading = false;
            video.error = Some("This video is no longer available.".into());
            let _ = events.send(Event::Media(MediaEvent::Video(Some(video))));
            return;
        };
        video.audio = audio;
        // Said before downloading a video that would only fail.
        if !audio && !icebreak_media::video_player::PLAYS_VIDEOS {
            video.loading = false;
            video.playing = false;
            video.error = Some(tr("Videos can't play on phones yet.").into());
            let _ = events.send(Event::Media(MediaEvent::Video(Some(video))));
            return;
        }
        let directory = icebreak_discord_api::cache::videos()
            .unwrap_or_else(|| std::env::temp_dir().join("icebreak-videos"));
        let discord = self.discord.clone();
        let fetch = move |from, to| {
            let (discord, url) = (discord.clone(), url.clone());
            async move { discord.download_part(&url, from, to, MAX_VIDEO_BYTES).await }
        };
        match icebreak_media::playback::Playback::start(
            video.clone(),
            &directory,
            size,
            if audio { None } else { Some(frame) },
            speakers,
            fetch,
        ) {
            Ok(playback) => {
                let _ = events.send(Event::Media(MediaEvent::Video(Some(
                    playback.video.clone(),
                ))));
                self.video = Some(playback);
            }
            Err(error) => {
                tracing::warn!(error = format!("{error:#}"), "could not play a video");
                video.loading = false;
                video.error = Some(if audio {
                    "Icebreak couldn't play this file.".into()
                } else {
                    "Icebreak couldn't play this video.".into()
                });
                let _ = events.send(Event::Media(MediaEvent::Video(Some(video))));
            }
        }
    }
}
