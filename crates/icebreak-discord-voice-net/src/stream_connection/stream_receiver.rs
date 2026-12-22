use super::*;

impl StreamReceiver {
    /// Watches the stream, telling Discord the viewer decodes `decodes`,
    /// most wanted first.
    pub fn start(server: StreamServer, decodes: Vec<Codec>) -> Result<Self> {
        let (user, channel, streamer) = ids(&server)?;
        let shared = Shared::new((0, 0), 0.0);
        *lock(&shared.offers) = decodes;
        // Frames waiting to be decoded; more means decoding can't keep up.
        let (frames, receiver) = channel::sync_channel(DECODE_QUEUE);
        // Opus frames waiting to be played: 320 ms.
        let (sounds, heard) = channel::sync_channel(16);
        let (stop, stopped) = oneshot::channel();
        spawn("icebreak-stream-receive", shared.clone(), move |shared| {
            Box::pin(async move {
                receive_stream(
                    &server,
                    user,
                    channel,
                    streamer,
                    &shared,
                    (frames, sounds),
                    stopped,
                )
                .await
            })
        })?;
        Ok(Self {
            frames: frames::Frames::new(receiver),
            sounds: Some(heard),
            shared,
            _stop: stop,
        })
    }

    /// The next whole frame, waiting at most `wait`.
    pub fn next(&self, wait: Duration) -> Option<ReceivedFrame> {
        self.frames.next(wait)
    }

    /// Whether another frame already waits behind the last one taken.
    pub fn more(&self) -> bool {
        self.frames.more()
    }

    /// The stream's sound, decrypted Opus frames, for a player of its own.
    /// It ends with the connection.
    pub fn take_sounds(&mut self) -> Option<channel::Receiver<ReceivedSound>> {
        self.sounds.take()
    }

    /// The stream's clocks: the sender reports that came, for its sound's
    /// player to say what's audible and for [`StreamClocks::skew`] to place
    /// each picture against it.
    pub fn clocks(&self) -> Arc<StreamClocks> {
        self.shared.clocks.clone()
    }

    /// Stops the transport-wide feedback, to measure a viewer without it.
    #[cfg(test)]
    pub(crate) fn without_feedback(&self) {
        self.shared.no_feedback.store(true, Ordering::Relaxed);
    }

    /// Asks the streamer for a keyframe, as after a frame that wouldn't decode.
    pub fn request_keyframe(&self) {
        self.shared.keyframe.store(true, Ordering::Relaxed);
    }

    pub fn link(&self) -> Link {
        lock(&self.shared.link).clone()
    }

    /// What came in so far, as of the last second.
    pub fn received(&self) -> ReceivedSoFar {
        *lock(&self.shared.received)
    }
}

pub(crate) fn video_attributes(
    ssrc: u32,
    video: u32,
    rtx: u32,
    (width, height): (u32, u32),
    fps: u32,
    max_bitrate: u64,
) -> Value {
    json!({
        "audio_ssrc": ssrc,
        "video_ssrc": video,
        "rtx_ssrc": rtx,
        "streams": [{
            "type": "video",
            "rid": rtp::STREAM_RID,
            "ssrc": video,
            "active": true,
            "quality": 100,
            "rtx_ssrc": rtx,
            "max_bitrate": max_bitrate,
            "max_framerate": fps,
            "max_resolution": {"type": "fixed", "width": width, "height": height},
        }],
    })
}

/// Select protocol's codecs for a sender: Opus, then each of `offers` by
/// priority, and `withdrawn` ones it can't encode any more. A sender
/// decodes nothing of its own stream.
pub(super) fn send_codecs(offers: &[Codec], withdrawn: &[Codec]) -> Value {
    let video = offers
        .iter()
        .map(|&codec| (codec, true))
        .chain(withdrawn.iter().map(|&codec| (codec, false)));
    codecs(video.map(|(codec, encode)| (codec, encode, matches!(codec, Codec::Vp8 | Codec::H264))))
}

/// Select protocol's codecs for a viewer: Opus, then each of `decodes` by
/// priority, to decode only.
pub(super) fn receive_codecs(decodes: &[Codec]) -> Value {
    codecs(decodes.iter().map(|&codec| (codec, false, true)))
}

/// Opus, then each video codec with whether it's encoded and decoded, most
/// wanted first.
pub(crate) fn codecs(video: impl Iterator<Item = (Codec, bool, bool)>) -> Value {
    let mut codecs =
        vec![json!({"name": "opus", "type": "audio", "priority": 1000, "payload_type": rtp::OPUS})];
    for (index, (codec, encode, decode)) in video.enumerate() {
        let (payload_type, rtx_payload_type) = codec.payload_types();
        codecs.push(json!({
            "name": codec.name(), "type": "video", "priority": 1000 * (index + 1),
            "payload_type": payload_type, "rtx_payload_type": rtx_payload_type,
            "encode": encode, "decode": decode,
        }));
    }
    Value::Array(codecs)
}

/// Who a stream's connection identifies as, and resumes as: the screen.
pub(super) fn identity(server: &StreamServer, user: u64, channel: u64) -> Identity {
    // Discord made a stream's DAVE group id just before its RTC server id,
    // in the one stream seen so far; Dave moves to the id the voice server
    // uses if this guess is wrong.
    let group = server
        .rtc_server_id
        .parse::<u64>()
        .map_or(channel, |id| id.saturating_sub(1));
    Identity {
        endpoint: server.endpoint.clone(),
        server_id: server.rtc_server_id.clone(),
        user_id: server.user_id.clone(),
        session_id: server.session_id.clone(),
        token: server.token.clone(),
        streams: json!([{"type": "screen", "rid": rtp::STREAM_RID, "quality": 100}]),
        user,
        group,
    }
}

/// Connects to a stream's server with the screen identity and codec offer.
pub(super) async fn open(
    server: &StreamServer,
    user: u64,
    channel: u64,
    codecs: Value,
) -> Result<Connection> {
    let identity = identity(server, user, channel);
    let streamer: Vec<u64> = stream::parse(&server.stream_key)
        .and_then(|(_, _, streamer)| streamer.parse().ok())
        .into_iter()
        .collect();
    let connection = Connection::open(&identity, codecs, &streamer, false).await?;
    tracing::info!(rtc_server = %server.rtc_server_id, channel, "connected to a Discord stream");
    Ok(connection)
}

/// Whether a keyframe is made for a request that came at `now`: the first
/// is, and then one a `KEYFRAME_REQUESTS` after the keyframe last made for
/// one, `answered`. A viewer asks at most that often while frames are lost,
/// and a streamer makes at most that often too, because every viewer who lost
/// the same packet asks at once and a keyframe is many times a frame: a run of
/// them at a rate that just dropped is lost in its turn, which asks again.
pub(super) fn keyframe_due(answered: Option<std::time::Instant>, now: std::time::Instant) -> bool {
    answered.is_none_or(|answered| now.duration_since(answered) >= KEYFRAME_REQUESTS)
}

/// The voice server's heartbeats, one an `interval` from now, and at least
/// every [`PING_EVERY`], as Discord's web client sends them: a heartbeat
/// still unanswered when the next is due means the server went silent.
pub(super) fn beats(interval: Duration) -> tokio::time::Interval {
    let interval = interval.min(PING_EVERY);
    tokio::time::interval_at(Instant::now() + interval, interval)
}

/// Resumes a stream's connection after `error` ended its websocket, which
/// had held since `up`, as Discord's client does for a call and a stream
/// alike. `None` when it resumed, the error when it needs a new connection
/// ([`reconnect`]), and an error when the stream ends.
pub(super) async fn resume(
    connection: &mut Connection,
    identity: &Identity,
    error: anyhow::Error,
    up: std::time::Instant,
    attempts: &mut u32,
) -> Result<Option<anyhow::Error>> {
    // A stream server that restarts or drains drops its connections, with
    // 4015 or without a word, or goes silent, and takes them back with a
    // resume.
    if stops_recovery(&error) || !retryable_open(&error) {
        return Err(error);
    }
    if up.elapsed() >= STEADY {
        *attempts = 0;
    }
    if *attempts >= RETRIES {
        return Err(error);
    }
    *attempts += 1;
    tracing::info!(
        error = format!("{error:#}"),
        "the stream connection dropped"
    );
    // The first try goes at once. Later tries give the server time.
    tokio::time::sleep(RECOVERY_WAIT * (*attempts - 1)).await;
    match connection.resume(identity).await {
        Ok(()) => Ok(None),
        Err(resume) if stops_recovery(&resume) => Err(resume),
        Err(resume) => Ok(Some(resume)),
    }
}

/// Connects to the stream's server again, offering `codecs`, when a resume
/// couldn't bring back the connection `dropped` ended.
pub(super) async fn reconnect(
    server: &StreamServer,
    user: u64,
    channel: u64,
    codecs: Value,
    attempts: &mut u32,
    dropped: anyhow::Error,
) -> Result<Connection> {
    tracing::info!(
        error = format!("{dropped:#}"),
        "couldn't resume the stream; connecting again"
    );
    loop {
        let again = match open(server, user, channel, codecs.clone()).await {
            Ok(again) => return Ok(again),
            Err(again) => again,
        };
        if *attempts >= RETRIES || stops_recovery(&again) || !retryable_open(&again) {
            return Err(again.context(format!("{dropped:#}")));
        }
        *attempts += 1;
        tracing::info!(code = ?closed(&again), "retrying the stream connection");
        tokio::time::sleep(RECOVERY_WAIT * (*attempts - 1)).await;
    }
}
