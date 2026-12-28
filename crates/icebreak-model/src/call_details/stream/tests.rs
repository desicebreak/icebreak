use super::*;
use crate::voice::SoundStats;

/// Every field set, with no `..Default`, so that a new one has to be given a
/// place here, where the report is read in full.
fn everything() -> LinkStats {
    LinkStats {
        pings: vec![40, 80],
        loss: Some(1.5),
        privacy_code: Some("123456789012345678901234567890".into()),
        stream: Some(StreamStats {
            engine: "Vulkan Video (renderD128, NVIDIA GeForce RTX 4090)".into(),
            hardware: true,
            codec: "AV1".into(),
            captured: "3440×1440 screen".into(),
            width: 2560,
            height: 1072,
            fps: 60,
            target_kbps: 12_000,
            sent_kbps: 9_800,
            sent_fps: 58,
            keyframe_requests: 3,
            packets: 2000,
            resent: 20,
            skipped: 7,
            left_card: Some(LeftCard::Convert),
            preview: Some(Delivery::Buffers),
            sound: Some(SoundStats {
                waiting_ms: 40,
                dropped_ms: 120,
            }),
        }),
        watching: Some(WatchStats {
            decoder: "FFmpeg VA-API (renderD129 (iHD))".into(),
            hardware: true,
            codec: "H264".into(),
            width: 1920,
            height: 1080,
            fps: 30,
            received_kbps: 5200,
            packets: 2000,
            lost: 0,
            repaired: 4,
            keyframe_requests: 1,
            dropped: 2,
            skew_ms: Some(-42),
            late: 5,
        }),
    }
}

/// The report in full: what the details show, under the build, then what
/// memory did, and nothing else; not the privacy code, and no name, id,
/// address or token.
#[test]
fn diagnostics_say_everything_the_details_show_and_nothing_else() {
    let text = diagnostics(
        "Icebreak 0.5.0 (abc1234)",
        &everything(),
        Some("rotterdam"),
        &[("Memory:", "Not short".to_owned())],
    );
    let expected = format!(
        "Icebreak 0.5.0 (abc1234)
{}

Connection
Average ping: 60 ms
Last ping: 80 ms
Outbound packet loss rate: 1.5%
Region: rotterdam

Sharing
Encoder: Vulkan Video on the GPU
GPU: renderD128, NVIDIA GeForce RTX 4090
Left the GPU's path: The GPU couldn't convert the picture
Codec: AV1
Captured: 3440×1440 screen
Resolution: 2560×1072 at 60 fps
Frames sent: 58 fps
Sending: 9.8 Mbit/s
Aiming for: 12.0 Mbit/s
Frames skipped (backed up): 7
Keyframes viewers asked for: 3
Packets sent: 2000
Packets resent: 20 (1.0%)
Shared sound waiting: 40 ms
Shared sound dropped: 120 ms
Pictures to the window: GPU buffers

Watching
Decoder: VA-API on the GPU
GPU: renderD129 (iHD)
Codec: H264
Resolution: 1920×1080 at 30 fps
Receiving: 5.2 Mbit/s
Packets received: 2000
Packets lost: 0
Packets resent to you: 4
Keyframes asked for: 1
Frames dropped: 2
Picture against sound: 42 ms behind
Late pictures skipped: 5
Pictures to the window: GPU buffers

This computer
Memory: Not short
",
        std::env::consts::OS
    );
    assert_eq!(text, expected);
}

#[test]
fn rows_without_a_value_are_left_out() {
    let share = StreamStats {
        engine: "x264".into(),
        ..Default::default()
    };
    let labels: Vec<_> = sharing_rows(&share, english)
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    for absent in [
        "GPU:",
        "Left the GPU's path:",
        "Captured:",
        "Shared sound waiting:",
        "Pictures to the window:",
    ] {
        assert!(!labels.contains(&absent), "{absent}");
    }
    let watch = watching_rows(&WatchStats::default(), english);
    let value = |label| {
        watch
            .iter()
            .find(|row| row.0 == label)
            .map(|row| row.1.as_str())
    };
    assert_eq!(value("Decoder:"), Some("Starting"));
    assert_eq!(value("Picture against sound:"), Some("Unknown"));
    assert_eq!(value("GPU:"), None);
    assert_eq!(value("Pictures to the window:"), None);
}

#[test]
fn a_picture_on_the_cpu_is_copied_to_the_window() {
    let watching = WatchStats {
        decoder: "FFmpeg".into(),
        skew_ms: Some(12),
        ..Default::default()
    };
    let rows = watching_rows(&watching, english);
    for row in [
        ("Decoder:", "FFmpeg on the CPU"),
        ("Picture against sound:", "12 ms ahead"),
        ("Pictures to the window:", "Copied through memory"),
    ] {
        assert!(rows.contains(&(row.0, row.1.to_owned())), "{row:?}");
    }
}

/// Every word goes through the caller's translation.
#[test]
fn the_tab_says_the_rows_in_its_words() {
    fn shout(text: &'static str) -> &'static str {
        match text {
            "Encoder:" => "ENCODER",
            "{} on the GPU" => "GPU: {}",
            other => other,
        }
    }
    let rows = sharing_rows(&everything().stream.unwrap(), shout);
    assert_eq!(rows[0], ("ENCODER", "GPU: Vulkan Video".to_owned()));
}

#[test]
fn says_where_the_stream_is_encoded() {
    let said = |engine, hardware| engine_words(engine, hardware, english);
    assert_eq!(said("h264_nvenc", true), "NVENC on the GPU");
    assert_eq!(said("av1_amf", true), "AMF on the GPU");
    assert_eq!(
        said("hevc_vaapi (renderD128, radeonsi)", true),
        "VA-API on the GPU"
    );
    assert_eq!(said("x264", false), "x264 on the CPU");
    assert_eq!(said("FFmpeg", false), "FFmpeg on the CPU");
    assert_eq!(rate(3812), "3.8 Mbit/s");
    assert_eq!(rate(800), "800 kbit/s");
}

/// The names Linux's GPU encoders and decoders report, as
/// `icebreak-media-hw` writes them, and the Windows card's path's.
#[test]
fn names_the_gpu_in_brackets() {
    for (engine, words, place) in [
        (
            "Vulkan Video (renderD128, AMD Radeon RX 6800 XT (RADV NAVI21))",
            "Vulkan Video on the GPU",
            "renderD128, AMD Radeon RX 6800 XT (RADV NAVI21)",
        ),
        (
            "FFmpeg VA-API (renderD129 (iHD))",
            "VA-API on the GPU",
            "renderD129 (iHD)",
        ),
        (
            "h264_nvenc (NVIDIA GeForce RTX 4090)",
            "NVENC on the GPU",
            "NVIDIA GeForce RTX 4090",
        ),
    ] {
        assert_eq!(engine_words(engine, true, english), words, "{engine}");
        let mut rows = Vec::new();
        gpu(&mut rows, engine, true, english);
        assert_eq!(rows, [("GPU:", place.to_owned())], "{engine}");
    }
}

/// What Windows' decoder reports, its adapter's name with brackets of its
/// own.
#[test]
fn names_the_windows_gpu_that_decodes() {
    let watching = WatchStats {
        decoder: "D3D11VA (Intel(R) UHD Graphics 770)".into(),
        hardware: true,
        ..Default::default()
    };
    let rows = watching_rows(&watching, english);
    for row in [
        ("Decoder:", "D3D11VA on the GPU"),
        ("GPU:", "Intel(R) UHD Graphics 770"),
        ("Pictures to the window:", "GPU buffers"),
    ] {
        assert!(rows.contains(&(row.0, row.1.to_owned())), "{row:?}");
    }
}
