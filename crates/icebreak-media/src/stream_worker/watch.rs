use std::path::PathBuf;

use super::{gpu_watch::GpuWatch, *};

/// What a watched stream shows, and where it decodes.
pub(super) struct Shows {
    /// The largest picture the frames file takes.
    pub(super) bounds: (u32, u32),
    /// The render node to decode on in hardware, when the window handed
    /// the worker its socket for GPU pictures.
    pub(super) gpu: Option<PathBuf>,
    /// No video at all: the window draws on the CPU.
    pub(super) sound_only: bool,
}

/// Shows someone's stream: whole frames from the connection, decoded on
/// the GPU the window draws on where it can and sent there as they are, or
/// decoded on the CPU and scaled down if they don't fit; and plays its
/// sound.
pub(super) fn watch(
    server: StreamServer,
    mut writer: Writer,
    shows: Shows,
    sound: Sound,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    let (max_width, max_height) = shows.bounds;
    let mut gpu = match shows.gpu {
        Some(node) if !shows.sound_only => GpuWatch::open(&node),
        _ => None,
    };
    let decodes = match &gpu {
        _ if shows.sound_only => {
            tracing::info!(
                "the window draws on the CPU, which shows no video: only the sound plays"
            );
            vec![]
        }
        Some(gpu) => gpu.decodes(),
        None => crate::decode::DECODES.to_vec(),
    };
    let mut receiver = StreamReceiver::start(server, decodes)?;
    let _player = receiver.take_sounds().and_then(|sounds| {
        stream_audio::Player::start(
            sounds,
            sound.speakers,
            sound.hearing.clone(),
            sound.volume.clone(),
        )
        .inspect_err(|error| tracing::warn!(error = format!("{error:#}"), "watching without sound"))
        .ok()
    });
    let mut decoder: Option<Decoder> = None;
    // A frame that doesn't fit scales through this, a picture of the size
    // shown; one that does goes straight into the shared frame.
    let (mut scratch, mut turned) = (vec![], vec![]);
    let mut waiting = Some(Instant::now());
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
            report(Report::Receiving(WatchStats {
                decoder: match (last, &gpu) {
                    (Some((_, true)), Some(gpu)) => gpu.engine(),
                    _ => decoder.as_ref().map_or("", Decoder::engine),
                }
                .to_owned(),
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
            }));
            measured = (now, received);
            decoded = 0;
        }
        if let Link::Ended(reason) = receiver.link() {
            bail!("Lost the stream: {reason}");
        }
        if retry_first_picture(&mut waiting, now) {
            receiver.request_keyframe();
        }
        let Some(frame) = receiver.next(Duration::from_millis(100)) else {
            continue;
        };
        // Once nothing has shown the stream for a while, its frames aren't
        // decoded either. When the window takes its last picture again, the
        // decoder starts again at a keyframe, which it asks for.
        if waiting.is_none() && unseen(&writer, gpu.as_ref()) {
            let since = *unseen_since.get_or_insert_with(Instant::now);
            if !resting && since.elapsed() >= REST_AFTER {
                tracing::info!("nothing shows the stream; decoding stops until something does");
                resting = true;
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
        let show = waiting.is_some() || !unseen(&writer, gpu.as_ref());
        let on_gpu = gpu.as_ref().is_some_and(|gpu| gpu.takes(frame.codec));
        let made = match gpu.as_mut() {
            Some(gpu) if on_gpu => gpu.decode(frame.codec, &frame.data, frame.orientation, show),
            _ => {
                if decoder
                    .as_ref()
                    .is_none_or(|decoder| decoder.codec() != frame.codec)
                {
                    decoder = Some(Decoder::new(frame.codec)?);
                }
                let Some(decoder) = decoder.as_mut() else {
                    continue;
                };
                // At the size the window draws it, which is mostly smaller
                // than the stream's: scaling the picture before it's made
                // RGBA costs less than the window scaling the RGBA.
                let most = match writer.wanted() {
                    Some((width, height)) => (width.min(max_width), height.min(max_height)),
                    None => (max_width, max_height),
                };
                decoder.decode(&frame.data).map(|picture| {
                    picture.map(|picture| {
                        if show {
                            show_stream_picture(
                                &mut writer,
                                picture.i420(),
                                Turn {
                                    turns: frame.orientation.turns,
                                    flip: frame.orientation.flip,
                                },
                                most,
                                &mut scratch,
                                &mut turned,
                            );
                        }
                        (picture.width, picture.height)
                    })
                })
            }
        };
        match made {
            Ok(Some(made)) => {
                decoded += 1;
                size = made;
                last = Some((frame.codec, on_gpu));
            }
            Ok(None) => continue,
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
/// CPU decodes or those the GPU does.
fn unseen(writer: &Writer, gpu: Option<&GpuWatch>) -> bool {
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

pub(super) fn test_pattern(
    mut sink: Sink,
    stop: &AtomicBool,
    report: &mut dyn FnMut(Report),
) -> Result<()> {
    let (width, height) = (640, 360);
    let mut reported = None;
    let mut due = Instant::now();
    let mut frame = 0u64;
    let mut rgba = vec![0; (width * height * 4) as usize];
    let mut picture = I420Buffer::new(width, height);
    while next_frame(&mut due, sink.fps, stop) {
        let shift = (frame * 4) as u32;
        for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (index as u32 % width, index as u32 / width);
            let bar = ((x + shift) * 8 / width) % 8;
            let level = 255 - (y * 128 / height) as u8;
            let on = |bit: u32| if bar & bit != 0 { level } else { 32 };
            pixel.copy_from_slice(&[on(4), on(2), on(1), 255]);
        }
        let (y_stride, u_stride, v_stride) = picture.strides();
        let (y, u, v) = picture.data_mut();
        // libyuv names formats by their order in a little-endian word: its
        // ABGR is R, G, B, A in memory.
        yuv_helper::abgr_to_i420(
            &rgba,
            width * 4,
            y,
            y_stride,
            u,
            u_stride,
            v,
            v_stride,
            width as i32,
            height as i32,
        );
        sink.captured = Some(("test pattern", width, height));
        let (w, h) = fit(width, height, sink.bounds);
        if reported != Some((w, h)) {
            report(Report::Sharing {
                width: w,
                height: h,
            });
            if reported.is_none() {
                report(Report::SourceSize { width, height });
            }
            reported = Some((w, h));
        }
        let scaled = ((w, h) != (width, height)).then(|| picture.scale(w as i32, h as i32));
        sink.frame(scaled.as_ref().unwrap_or(&picture))?;
        // Colour bars are all it shares.
        let previous_fps = sink.fps;
        let _switch = sink.check(report)?;
        if previous_fps != sink.fps {
            due = Instant::now() + Duration::from_secs(1) / sink.fps;
        }
        frame += 1;
    }
    Ok(())
}
