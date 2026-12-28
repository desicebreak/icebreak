//! The Stream tab's rows, how a shared screen goes out and how a watched one
//! comes in, and the connection and both as text for a bug report. No names,
//! ids, addresses or tokens: only what the machine does with the pictures.

use icebreak_text::i18n::{fill, later};

use super::{average, last_ping, loss, milliseconds};
use crate::voice::{Delivery, LeftCard, LinkStats, StreamStats, WatchStats};

/// How the rows' words are said: the window's `tr`, or [`english`].
pub type Words = fn(&'static str) -> &'static str;

/// The words as they're written, which the copied report keeps whatever
/// language the window speaks, for whoever reads it.
pub fn english(text: &'static str) -> &'static str {
    text
}

/// An engine's name, and the GPU it names in brackets, as workers report
/// them: "Vulkan Video (renderD128, NVIDIA GeForce RTX 4090)",
/// "FFmpeg VA-API (renderD129 (iHD))", "h264_nvenc".
fn parts(engine: &str) -> (&str, &str) {
    engine
        .split_once(" (")
        .map_or((engine, ""), |(name, place)| {
            (name, place.strip_suffix(')').unwrap_or(place))
        })
}

/// An encoder or decoder in words, without its GPU: `engine` is its name as
/// its worker reports it, `hardware` whether it runs on the GPU, which the
/// worker says too.
pub fn engine_words(engine: &str, hardware: bool, words: Words) -> String {
    let name = parts(engine).0;
    let name = match name.rsplit_once('_') {
        Some((_, "nvenc")) => "NVENC",
        Some((_, "amf")) => "AMF",
        Some((_, "vaapi")) => "VA-API",
        _ => name.strip_prefix("FFmpeg ").unwrap_or(name),
    };
    let on = words(if hardware {
        later("{} on the GPU")
    } else {
        later("{} on the CPU")
    });
    fill(on, &[&name])
}

/// A bitrate as people read it: "3.8 Mbit/s", or "800 kbit/s" below one.
pub fn rate(kbps: u32) -> String {
    if kbps >= 1000 {
        format!("{:.1} Mbit/s", f64::from(kbps) / 1000.0)
    } else {
        format!("{kbps} kbit/s")
    }
}

/// A size and frame rate: "1920×1080 at 60 fps".
fn picture(width: u32, height: u32, fps: u32, words: Words) -> String {
    fill(words(later("{0}×{1} at {2} fps")), &[&width, &height, &fps])
}

/// A count, and what share of `of` it is when there's any: "12 (0.4%)".
fn share(count: u64, of: u64) -> String {
    if count == 0 || of == 0 {
        count.to_string()
    } else {
        format!("{count} ({:.1}%)", count as f64 * 100.0 / of as f64)
    }
}

fn left_card(why: LeftCard, words: Words) -> &'static str {
    words(match why {
        LeftCard::Capture => later("Screen capture didn't start"),
        LeftCard::NoPicture => later("Screen capture gave no picture"),
        LeftCard::CaptureStopped => later("Screen capture stopped"),
        LeftCard::Convert => later("The GPU couldn't convert the picture"),
        LeftCard::Encoder => later("The GPU's encoder failed"),
    })
}

fn delivery(how: Delivery, words: Words) -> &'static str {
    words(match how {
        Delivery::Buffers => later("GPU buffers"),
        Delivery::Copies => later("Copied through memory"),
    })
}

/// How far a picture is from the sound, or that it can't be known.
fn skew(skew_ms: Option<i32>, words: Words) -> String {
    match skew_ms {
        None => words(later("Unknown")).to_owned(),
        Some(0) => "0 ms".to_owned(),
        Some(ahead @ 1..) => fill(words(later("{} ms ahead")), &[&ahead]),
        Some(behind) => fill(words(later("{} ms behind")), &[&behind.unsigned_abs()]),
    }
}

/// The GPU row, for an engine that runs on one and names it.
fn gpu(rows: &mut Vec<(&'static str, String)>, engine: &str, hardware: bool, words: Words) {
    let place = parts(engine).1;
    if hardware && !place.is_empty() {
        rows.push((words(later("GPU:")), place.to_owned()));
    }
}

/// The Stream tab's rows for the screen this account shares. A row whose
/// value nothing gave isn't listed.
pub fn sharing_rows(stream: &StreamStats, words: Words) -> Vec<(&'static str, String)> {
    let mut rows = vec![(
        words(later("Encoder:")),
        engine_words(&stream.engine, stream.hardware, words),
    )];
    gpu(&mut rows, &stream.engine, stream.hardware, words);
    if let Some(why) = stream.left_card {
        rows.push((
            words(later("Left the GPU's path:")),
            left_card(why, words).to_owned(),
        ));
    }
    rows.push((words(later("Codec:")), stream.codec.clone()));
    if !stream.captured.is_empty() {
        rows.push((words(later("Captured:")), stream.captured.clone()));
    }
    rows.extend([
        (
            words(later("Resolution:")),
            picture(stream.width, stream.height, stream.fps, words),
        ),
        (
            words(later("Frames sent:")),
            fill(words(later("{} fps")), &[&stream.sent_fps]),
        ),
        (words(later("Sending:")), rate(stream.sent_kbps)),
        (words(later("Aiming for:")), rate(stream.target_kbps)),
        (
            words(later("Frames skipped (backed up):")),
            stream.skipped.to_string(),
        ),
        (
            words(later("Keyframes viewers asked for:")),
            stream.keyframe_requests.to_string(),
        ),
        (words(later("Packets sent:")), stream.packets.to_string()),
        (
            words(later("Packets resent:")),
            share(stream.resent, stream.packets),
        ),
    ]);
    if let Some(sound) = stream.sound {
        rows.extend([
            (
                words(later("Shared sound waiting:")),
                format!("{} ms", sound.waiting_ms),
            ),
            (
                words(later("Shared sound dropped:")),
                format!("{} ms", sound.dropped_ms),
            ),
        ]);
    }
    if let Some(how) = stream.preview {
        rows.push((
            words(later("Pictures to the window:")),
            delivery(how, words).to_owned(),
        ));
    }
    rows
}

/// The Stream tab's rows for the stream this account watches. What only a
/// decoded picture tells isn't listed before the first.
pub fn watching_rows(watching: &WatchStats, words: Words) -> Vec<(&'static str, String)> {
    let started = !watching.decoder.is_empty();
    let decoder = if started {
        engine_words(&watching.decoder, watching.hardware, words)
    } else {
        words(later("Starting")).to_owned()
    };
    let mut rows = vec![(words(later("Decoder:")), decoder)];
    gpu(&mut rows, &watching.decoder, watching.hardware, words);
    if !watching.codec.is_empty() {
        rows.push((words(later("Codec:")), watching.codec.clone()));
    }
    if watching.width > 0 {
        rows.push((
            words(later("Resolution:")),
            picture(watching.width, watching.height, watching.fps, words),
        ));
    }
    rows.extend([
        (words(later("Receiving:")), rate(watching.received_kbps)),
        (
            words(later("Packets received:")),
            watching.packets.to_string(),
        ),
        (
            words(later("Packets lost:")),
            share(watching.lost, watching.packets),
        ),
        (
            words(later("Packets resent to you:")),
            watching.repaired.to_string(),
        ),
        (
            words(later("Keyframes asked for:")),
            watching.keyframe_requests.to_string(),
        ),
        (
            words(later("Frames dropped:")),
            watching.dropped.to_string(),
        ),
        (
            words(later("Picture against sound:")),
            skew(watching.skew_ms, words),
        ),
        (
            words(later("Late pictures skipped:")),
            watching.late.to_string(),
        ),
    ]);
    // A decoder on the GPU sends the window its buffers; one on the CPU,
    // copies.
    if started {
        let how = if watching.hardware {
            Delivery::Buffers
        } else {
            Delivery::Copies
        };
        rows.push((
            words(later("Pictures to the window:")),
            delivery(how, words).to_owned(),
        ));
    }
    rows
}

/// Everything the details show, as text for a bug report: `build`, the
/// build's one-line summary, then the connection (with a DM call's
/// `region`), each stream's rows and `memory`'s, as
/// `icebreak_memory::rows` gives them.
pub fn diagnostics(
    build: &str,
    stats: &LinkStats,
    region: Option<&str>,
    memory: &[(&str, String)],
) -> String {
    use std::fmt::Write as _;
    // Writing to a String can't fail.
    let mut text = String::new();
    let _ = writeln!(text, "{build}\n{}\n\nConnection", std::env::consts::OS);
    let average = average(&stats.pings).map_or_else(|| "Unknown".to_owned(), milliseconds);
    let _ = writeln!(text, "Average ping: {average}");
    if let Some(ping) = last_ping(stats) {
        let _ = writeln!(text, "Last ping: {ping}");
    }
    if let Some(loss) = loss(stats) {
        let _ = writeln!(text, "Outbound packet loss rate: {loss}");
    }
    if let Some(region) = region {
        let _ = writeln!(text, "Region: {region}");
    }
    let sections = [
        (
            "Sharing",
            stats
                .stream
                .as_ref()
                .map(|stream| sharing_rows(stream, english)),
        ),
        (
            "Watching",
            stats
                .watching
                .as_ref()
                .map(|watching| watching_rows(watching, english)),
        ),
    ];
    for (title, rows) in sections {
        let Some(rows) = rows else { continue };
        let _ = writeln!(text, "\n{title}");
        for (label, value) in rows {
            let _ = writeln!(text, "{label} {value}");
        }
    }
    if !memory.is_empty() {
        let _ = writeln!(text, "\nThis computer");
        for (label, value) in memory {
            let _ = writeln!(text, "{label} {value}");
        }
    }
    text
}

#[cfg(test)]
mod tests;
