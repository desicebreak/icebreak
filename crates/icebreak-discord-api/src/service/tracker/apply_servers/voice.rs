use super::*;

impl Tracker {
    pub(super) fn apply_voice(&mut self, event: &Event, data: &Value) -> bool {
        match event {
            Event::VoiceStateUpdate => match data["guild_id"].as_str() {
                Some(guild) => {
                    let member = self.learn_member(guild, &data["member"]);
                    let voice = self.voice_state(guild, data, event);
                    member || voice
                }
                // In a DM or group DM call.
                None => self.voice_state(PRIVATE, data, event),
            },
            // Calls in DMs and group DMs. Discord sends one for each call
            // going on when Icebreak connects, as its capabilities ask.
            Event::CallCreate | Event::CallUpdate => {
                let Some(channel) = data["channel_id"].as_str() else {
                    return false;
                };
                let known = self.calls.contains_key(channel);
                let call = self.calls.entry(channel.to_owned()).or_default();
                // Discord's client names the region only once someone has
                // changed it during the call; until then it is Automatic.
                let region = match data.get("region") {
                    Some(region) => region.as_str().map(Arc::from),
                    None => call.region.clone(),
                };
                call.region_updated = matches!(event, Event::CallUpdate)
                    && known
                    && (call.region_updated || call.region != region);
                call.region = region;
                call.ringing = data["ringing"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|user| user.as_str().map(str::to_owned))
                    .collect();
                for state in data["voice_states"].as_array().into_iter().flatten() {
                    self.voice_state(PRIVATE, state, event);
                }
                true
            }
            Event::CallDelete => {
                let Some(channel) = data["channel_id"].as_str() else {
                    return false;
                };
                let mut changed = self.calls.remove(channel).is_some();
                let mut removed = 0usize;
                if let Some(private) = self.voice.get_mut(PRIVATE) {
                    let before = private.len();
                    private.retain(|_, entry| entry.channel != channel);
                    removed = before - private.len();
                    if private.is_empty() {
                        self.voice.remove(PRIVATE);
                    }
                }
                if removed > 0 {
                    self.voice_gen = self.voice_gen.wrapping_add(1);
                    changed = true;
                }
                tracing::debug!(
                    target: VOICE_PRESENCE,
                    channel,
                    removed,
                    "CALL_DELETE"
                );
                changed
            }
            Event::VoiceChannelStartTimeUpdate => {
                let Some(id) = data["id"].as_str() else {
                    return false;
                };
                self.voice_start(id, start_time(&data["voice_start_time"]))
            }
            // Discord sends STREAM_CREATE to the streamer and those who
            // watch, naming the stream's server again when it moves.
            Event::StreamCreate | Event::StreamUpdate | Event::StreamDelete => {
                let Some(key) = data["stream_key"].as_str() else {
                    return false;
                };
                let rtc = data["rtc_server_id"].as_str().map(str::to_owned);
                match (event, rtc) {
                    (Event::StreamDelete, _) => {
                        self.streams.remove(key);
                    }
                    (Event::StreamCreate, Some(rtc)) => {
                        self.streams.insert(key.to_owned(), rtc);
                    }
                    (Event::StreamUpdate, Some(rtc)) => {
                        if let Some(known) = self.streams.get_mut(key) {
                            *known = rtc;
                        }
                    }
                    _ => {}
                }
                false
            }
            _ => false,
        }
    }
}
