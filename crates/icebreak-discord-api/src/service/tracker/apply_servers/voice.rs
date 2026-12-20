use super::*;

impl Tracker {
    pub(super) fn apply_voice(&mut self, event: &Event, data: &Value) -> bool {
        match event {
            Event::VoiceStateUpdate => {
                match data["guild_id"].as_str() {
                    Some(guild) => {
                        self.learn_member(guild, &data["member"]);
                        self.voice_state(guild, data, event);
                    }
                    // In a DM or group DM call.
                    None => self.voice_state(PRIVATE, data, event),
                }
                true
            }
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
                self.calls.remove(channel);
                let before = self.voice.len();
                self.voice
                    .retain(|(guild, _), entry| guild != PRIVATE || entry.channel != channel);
                tracing::debug!(
                    target: VOICE_PRESENCE,
                    channel,
                    removed = before - self.voice.len(),
                    "CALL_DELETE"
                );
                true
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
