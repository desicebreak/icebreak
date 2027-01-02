//! A video as an animation: its first picture, and how long each shows.

use std::io::Cursor;

use icebreak_model::chat::{Picture, Pixels};

use super::{Next, Video, fit};

/// How much of a video becomes an animation; the rest is left out.
const ANIMATION_MS: u64 = 60_000;
/// The most pictures such an animation keeps: a minute at 60 a second.
const ANIMATION_FRAMES: usize = 3600;
/// How far apart in the file pictures next to each other may be: some are
/// decoded ahead of those they're between.
const REORDERED: usize = 32;

/// A video as an animation that fits `width` by `height`, as a GIF is:
/// silent, looping, at most a minute of it. Each picture shows until the
/// next one's time, and the last until the video's end, as a GIF's often
/// lingers; any without a time, and a last the file gives no end, as long as
/// the one before. A video that fails partway shows what came before.
pub fn decode_animation(data: &[u8], width: u32, height: u32) -> Option<Picture> {
    decode_kept_animation(data, width, height, None)
}

/// [`decode_animation`], reading the frames from `kept` when it's `data`'s
/// file, rather than from a copy of `data`.
pub(crate) fn decode_kept_animation(
    data: &[u8],
    width: u32,
    height: u32,
    kept: Option<&std::path::Path>,
) -> Option<Picture> {
    // Decoding every picture only to learn its time took most of the wait for
    // the first.
    let listed = listed_times(data);
    let mut video = match listed {
        Some(_) => Video::open_with(Cursor::new(data), false, 1),
        None => Video::open(Cursor::new(data), false),
    }?;
    let (width, height) = fit(video.width, video.height, width, height);
    let Next::Picture(first) = next_picture(&mut video)? else {
        return None;
    };
    let mut rgba = vec![0; width as usize * height as usize * 4];
    video.picture(&mut rgba, width, height).ok()?;
    let (times, ended) = listed.unwrap_or_else(|| decoded_times(&mut video, first));
    let delays = delays(&times, video.duration_ms.filter(|_| ended));
    let animation =
        (delays.len() > 1).then(|| crate::decoders::video_animation(data, kept, delays));
    Some(Picture {
        width,
        height,
        rgba: Pixels::new(width, height, rgba),
        animation,
    })
}

/// Decodes up to the next picture, or the end; none once it fails.
fn next_picture(video: &mut Video<'_>) -> Option<Next> {
    loop {
        match video.decode() {
            Ok(Next::Sound(_) | Next::Packet) => {}
            Ok(next) => return Some(next),
            Err(error) => {
                tracing::debug!(%error, "could not decode a video's picture");
                return None;
            }
        }
    }
}

/// When each picture shows, and whether those are all the file has.
type Times = (Vec<Option<u64>>, bool);

/// The pictures' times as the file lists them, without decoding any; none
/// when it doesn't.
fn listed_times(data: &[u8]) -> Option<Times> {
    let mut video = Video::open_with(Cursor::new(data), false, 1)?;
    let (mut times, mut later, mut ended) = (Vec::new(), 0, false);
    while times.len() <= ANIMATION_FRAMES + REORDERED && later < REORDERED {
        let Some(time) = video.next_time().ok()? else {
            ended = true;
            break;
        };
        later += usize::from(time >= ANIMATION_MS);
        times.push(time);
    }
    times.sort_unstable();
    (!times.is_empty()).then(|| (times.into_iter().map(Some).collect(), ended))
}

/// The pictures' times from `first`, the one decoded last, by decoding the
/// rest.
fn decoded_times(video: &mut Video<'_>, first: Option<u64>) -> Times {
    let mut times = vec![first];
    let mut next = Some(Next::Picture(first));
    while let Some(Next::Picture(time)) = next {
        if time.is_some_and(|time| time >= ANIMATION_MS) || times.len() > ANIMATION_FRAMES {
            return (times, false);
        }
        next = next_picture(video);
        if let Some(Next::Picture(time)) = next {
            times.push(time);
        }
    }
    (times, next.is_some())
}

/// How long each picture shows, of a video that ends at `end`, when that's
/// known and `times` are all it has.
fn delays(times: &[Option<u64>], end: Option<u64>) -> Vec<u32> {
    let mut delays = Vec::with_capacity(times.len());
    let (mut shows, mut delay) = (times.first().copied().flatten().unwrap_or(0), 100);
    for time in times.iter().skip(1) {
        // Pictures whose times don't move on would otherwise run to the end
        // of the file.
        if shows >= ANIMATION_MS || delays.len() >= ANIMATION_FRAMES {
            delays.push(delay);
            return delays;
        }
        let time = time.unwrap_or(shows + u64::from(delay));
        if time > shows {
            delay = (time - shows).min(10_000) as u32;
        }
        delays.push(delay);
        shows = shows.max(time);
    }
    delays.push(match end {
        Some(end) if end > shows => (end - shows).min(10_000) as u32,
        _ => delay,
    });
    delays
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_times_a_file_lists_are_those_its_pictures_decode_at() {
        let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../testing/fixtures");
        // Another folder's files too, to compare more than the fixtures.
        let folder = std::env::var("ICEBREAK_TEST_VIDEOS").unwrap_or(fixtures.into());
        let mut compared = 0;
        for (number, file) in std::fs::read_dir(folder).unwrap().enumerate() {
            let data = std::fs::read(file.unwrap().path()).unwrap_or_default();
            if !crate::video::is_video(&data) {
                continue;
            }
            let Some(mut video) = Video::open(Cursor::new(&data[..]), false) else {
                continue;
            };
            let Some(Next::Picture(first)) = next_picture(&mut video) else {
                continue;
            };
            let end = video.duration_ms;
            let told = |(times, ended): Times| delays(&times, end.filter(|_| ended));
            let decoded = told(decoded_times(&mut video, first));
            if let Some(listed) = listed_times(&data) {
                assert_eq!(told(listed), decoded, "video {number}");
                compared += 1;
            }
        }
        assert!(compared > 10, "{compared}");
    }
}
