use super::{cpu_watch::CpuWatch, gpu_watch::GpuWatch, types::GpuTarget, *};
use icebreak_discord_voice_net::av_timing::LatePictures;

/// What a watched stream shows, and where it decodes.
pub(super) struct Shows {
    /// The largest picture the frames file takes.
    pub(super) bounds: (u32, u32),
    /// The GPU to decode on in hardware, when the window handed the
    /// worker its socket for GPU pictures.
    pub(super) gpu: Option<GpuTarget>,
    /// No video at all: the window draws on the CPU.
    pub(super) sound_only: bool,
}

/// Shows someone's stream: whole frames from the connection, decoded on the
/// GPU the window draws on and sent there as they are, or off Linux, where
/// no GPU takes their codec, decoded on the CPU and scaled down if they
/// don't fit; and plays its sound. A stream nothing here decodes plays only
/// its sound, and the window says so.
pub(super) fn watch(
    server: StreamServer,
    mut writer: Writer,
    shows: Shows,
    sound: Sound,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    let mut gpu = if shows.sound_only {
        None
    } else {
        GpuWatch::open(shows.gpu.as_ref(), &mut writer)
    };
    let mut cpu = CpuWatch::open();
    let decodes = if shows.sound_only {
        tracing::info!("the window draws on the CPU, which shows no video: only the sound plays");
        vec![]
    } else {
        // The GPU's codecs first, then any only the CPU decodes, such as VP8
        // on Windows.
        let mut decodes = gpu.as_ref().map_or_else(Vec::new, GpuWatch::decodes);
        for codec in cpu.as_ref().map_or_else(Vec::new, CpuWatch::decodes) {
            if !decodes.contains(&codec) {
                decodes.push(codec);
            }
        }
        decodes
    };
    // Whether the window was told no decoder here takes the video.
    let mut undecodable = false;
    // The codec the GPU last refused this kind of video in, such as 10-bit
    // H264: only its keyframes are tried again, and nothing rests meanwhile,
    // though the window takes no pictures.
    let mut refused: Option<Codec> = None;
    if decodes.is_empty() && !shows.sound_only {
        tracing::warn!("nothing here decodes video: only the sound plays");
        report(Report::Undecodable);
        undecodable = true;
    }
    let mut receiver = StreamReceiver::start(server, decodes)?;
    let clocks = receiver.clocks();
    let _player = receiver.take_sounds().and_then(|sounds| {
        stream_audio::Player::start(
            sounds,
            sound.speakers,
            sound.hearing.clone(),
            sound.volume.clone(),
            clocks.clone(),
        )
        .inspect_err(|error| tracing::warn!(error = format!("{error:#}"), "watching without sound"))
        .ok()
    });
    // Until the first picture shows; asks for keyframes meanwhile.
    let mut waiting = (!undecodable).then(Instant::now);
    let mut failures = 0u64;
    // Since when nothing has shown the pictures, and whether the decoder
    // rests meanwhile, with when it last asked for the keyframe to wake on.
    let (mut unseen_since, mut resting, mut asked) = (None::<Instant>, false, None::<Instant>);
    // For the Stream tab: what had come in at the last report, and the
    // pictures decoded and their size since.
    let mut measured = (Instant::now(), ReceivedSoFar::default());
    let (mut decoded, mut size) = (0u32, (0, 0));
    // The codec of the last picture, and whether the GPU decoded it.
    let mut last: Option<(Codec, bool)> = None;
    // Pictures the sound has passed, and those left unshown for it.
    let (mut late, mut skipped) = (LatePictures::default(), 0u64);
    // How far the last picture was from the sound, in microseconds: positive
    // ahead of it, `None` while unknown.
    let mut skew = None;
    while !stop.load(Ordering::Relaxed) {
        while let Ok(control) = sound.controls.try_recv() {
            match control {
                Control::Hear(hearing) => sound.hearing.store(hearing, Ordering::Relaxed),
                Control::Volume(volume) => sound.volume.set(volume),
                _ => {}
            }
        }
        let now = Instant::now();
        if now.duration_since(measured.0) >= SENDING_EVERY {
            let received = receiver.received();
            let (since, before) = measured;
            let milliseconds = now.duration_since(since).as_millis().max(1) as u64;
            let bits = received.video_bytes.saturating_sub(before.video_bytes) * 8;
            let (decoder, hardware) = match (last, &gpu) {
                (Some((_, true)), Some(gpu)) => (gpu.engine(), true),
                _ => (cpu.as_ref().map_or("", CpuWatch::engine), false),
            };
            report(Report::Receiving(WatchStats {
                decoder: decoder.to_owned(),
                hardware,
                codec: last.map_or("", |(codec, _)| codec.name()).to_owned(),
                width: size.0,
                height: size.1,
                fps: (u64::from(decoded) * 1000 / milliseconds) as u32,
                received_kbps: (bits / milliseconds) as u32,
                packets: received.video_packets,
                lost: received.lost,
                repaired: received.repaired,
                keyframe_requests: received.keyframe_requests,
                dropped: failures + received.unreadable + received.behind,
                // Microseconds, never more than ten seconds apart.
                skew_ms: skew.map(|skew| (skew / 1000) as i32),
                late: skipped,
            }));
            measured = (now, received);
            decoded = 0;
            if let Some(skew) = skew.take() {
                tracing::debug!(
                    skew_ms = skew / 1000,
                    skipped,
                    "the stream's picture against its sound"
                );
            }
        }
        if let Link::Ended(reason) = receiver.link() {
            bail!("Lost the stream: {reason}");
        }
        if retry_first_picture(&mut waiting, now) {
            receiver.request_keyframe();
        }
        // A phone says when nothing shows the stream: its decoder goes at once,
        // and decoding waits for a keyframe once something does again.
        if let Some(gpu) = gpu.as_mut().filter(|gpu| gpu.hidden()) {
            gpu.rest();
            resting = true;
        }
        let Some(frame) = receiver.next(Duration::from_millis(100)) else {
            continue;
        };
        if refused == Some(frame.codec) && !frame.keyframe {
            continue;
        }
        // Once nothing has shown the stream for a while, its frames aren't
        // decoded either. When the window takes its last picture again, the
        // decoder starts again at a keyframe, which it asks for.
        if gpu.as_ref().is_some_and(GpuWatch::hidden)
            || (waiting.is_none() && refused.is_none() && unseen(&writer, gpu.as_mut()))
        {
            let since = *unseen_since.get_or_insert_with(Instant::now);
            if !resting && since.elapsed() >= REST_AFTER {
                tracing::info!("nothing shows the stream; decoding stops until something does");
                resting = true;
                if let Some(gpu) = gpu.as_mut() {
                    gpu.rest();
                }
            }
            if resting {
                continue;
            }
        } else {
            unseen_since = None;
            if resting && !frame.keyframe {
                if asked.is_none_or(|asked| asked.elapsed() >= Duration::from_secs(1)) {
                    receiver.request_keyframe();
                    asked = Some(Instant::now());
                }
                continue;
            }
            (resting, asked) = (false, None);
        }
        // Decoded all the same until the decoder rests, since the frames
        // after it build on it, but not shown while nothing shows them.
        let mut show = waiting.is_some() || refused.is_some() || !unseen(&writer, gpu.as_mut());
        // Nor the ones the sound has passed, once a first one shows, when a
        // newer one is there to show instead: the last before a still screen
        // must not be left out.
        let at = Instant::now();
        skew = clocks.skew(frame.ssrc, frame.timestamp, at);
        if waiting.is_none() && refused.is_none() && late.drops(skew, at) && receiver.more() {
            skipped += u64::from(show);
            show = false;
        }
        let on_gpu = gpu.as_ref().is_some_and(|gpu| gpu.takes(frame.codec));
        let made = match (gpu.as_mut(), cpu.as_mut()) {
            (Some(gpu), _) if on_gpu => {
                gpu.decode(frame.codec, &frame.data, frame.orientation, show)
            }
            (_, Some(cpu)) if cpu.takes(frame.codec) => {
                cpu.decode(&frame, &mut writer, shows.bounds, show)
            }
            _ => {
                if !undecodable {
                    tracing::warn!(codec = ?frame.codec, "nothing here decodes the stream's video");
                    report(Report::Undecodable);
                    undecodable = true;
                    waiting = None;
                }
                continue;
            }
        };
        match made {
            Ok(Some(made)) => {
                decoded += 1;
                size = made;
                last = Some((frame.codec, on_gpu));
                // The stream is of a kind that decodes again.
                if refused.take().is_some() {
                    undecodable = false;
                    waiting = Some(at);
                }
            }
            Ok(None) => continue,
            Err(error) if GpuWatch::unsupported(&error) => {
                failures += 1;
                if refused.replace(frame.codec).is_none() {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        codec = ?frame.codec,
                        "the stream's video doesn't decode here"
                    );
                    report(Report::Undecodable);
                    undecodable = true;
                    waiting = None;
                }
                continue;
            }
            Err(error) => {
                failures += 1;
                // The first of a run, and then now and again.
                if failures == 1 || failures.is_multiple_of(100) {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        failures,
                        keyframe = frame.keyframe,
                        size = frame.data.len(),
                        on_gpu,
                        "a stream frame didn't decode"
                    );
                }
                receiver.request_keyframe();
                continue;
            }
        }
        if show && waiting.take().is_some() {
            let (width, height) = size;
            tracing::info!(width, height, codec = ?frame.codec, on_gpu, "showing the stream");
            report(Report::Streaming);
        }
    }
    Ok(())
}

/// Whether nothing has taken the stream's pictures for a while, those the
/// CPU decodes off Linux or those the GPU does.
fn unseen(writer: &Writer, gpu: Option<&mut GpuWatch>) -> bool {
    writer.unseen() || gpu.is_some_and(GpuWatch::unseen)
}

/// Sleeps until the next frame is due, or returns false once told to stop.
pub(super) fn next_frame(due: &mut Instant, fps: u32, stop: &AtomicBool) -> bool {
    if let Some(wait) = due.checked_duration_since(Instant::now()) {
        std::thread::sleep(wait);
    }
    *due = (*due + Duration::from_secs(1) / fps).max(Instant::now());
    !stop.load(Ordering::Relaxed)
}

/// How long a share waits at each of its `fps` frames for the capture's next
/// picture. A compositor's clock and the share's drift apart, so a share that
/// only looked would find none at one frame and two at the next, and lose
/// one. Short, so that a still screen's controls don't wait on it.
#[cfg(target_os = "linux")]
pub(crate) fn picture_wait(fps: u32) -> Duration {
    (Duration::from_secs(1) / fps.max(1)).min(Duration::from_millis(50))
}

/// The test pattern's red, green and blue at (`x`, `y`) in picture `frame`
/// of a pattern `size` large: eight bars that move left, darker below.
pub(super) fn bars(x: u32, y: u32, frame: u64, (width, height): (u32, u32)) -> [u8; 3] {
    let shift = (frame * 4) as u32;
    let bar = ((x + shift) * 8 / width) % 8;
    let level = 255 - (y * 128 / height) as u8;
    let on = |bit: u32| if bar & bit != 0 { level } else { 32 };
    [on(4), on(2), on(1)]
}
