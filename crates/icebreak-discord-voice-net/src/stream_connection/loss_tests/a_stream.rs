use super::*;

/// 1080p60 for 10 s through a path that loses 5, 10 and 20% of packets
/// both ways in bursts of three on average, 50 ms each way, and 10% at
/// 120 ms each way, as a Go Live stream on a poor or far connection to
/// Discord's server: the viewer gets a picture within a second and a half
/// and never waits longer than a second for the next, at least 85% of frames
/// show, and none that shows is one a decoder would smear.
///
/// The exception is a packet given up: when every request for it, or every
/// answer, is lost, the viewer gives up on it after [`rtp::GIVE_UP`] and
/// waits for a keyframe, so a stream the viewer reports a loss on may freeze
/// up to [`rtp::GIVE_UP`] and a second more, and show 75% of its frames. How
/// often that happens in a run depends on how the threads interleave a
/// request with its answer, which no seed fixes; the 1 s and 85% hold for
/// every stream that lost nothing.
#[test]
pub(super) fn a_stream_survives_bursty_loss() {
    let runs: Vec<_> = [
        (0.0, 50, 1),
        (0.05, 50, 2),
        (0.10, 50, 3),
        (0.20, 50, 4),
        (0.10, 120, 5),
    ]
    .into_iter()
    .map(|(average, delay, seed)| {
        std::thread::spawn(move || {
            let loss = Loss {
                average,
                burst: 3.0,
                policer: None,
            };
            let delay = Duration::from_millis(delay);
            (
                format!(
                    "{:.0}% loss, {} ms each way",
                    average * 100.0,
                    delay.as_millis()
                ),
                stream_across(loss, delay, 60, 10, seed * 0x5851_f42d, true),
            )
        })
    })
    .collect();
    let mut failures = vec![];
    for run in runs {
        let (name, watched) = run.join().unwrap();
        let line = describe(&name, &watched);
        eprintln!("{line}");
        let shown = watched.shown as f64 / watched.sent.max(1) as f64;
        let (longest, least) = if watched.received.lost > 0 {
            (rtp::GIVE_UP + Duration::from_secs(1), 0.75)
        } else {
            (Duration::from_secs(1), 0.85)
        };
        if watched.broken > 0
            || watched
                .first_picture
                .is_none_or(|first| first > Duration::from_millis(1500))
            || watched.longest_freeze > longest
            || shown < least
        {
            failures.push(line);
        }
    }
    assert!(
        failures.is_empty(),
        "streams that fell apart:\n{}",
        failures.join("\n")
    );
}

/// 1080p60 for 15 s through a path policed at 1 and 2 Mbit/s, under the 2.5
/// Mbit/s a stream starts at, as a viewer's slow or throttled downlink: with
/// the viewer's transport-wide feedback the server's estimate brings the stream
/// under the policer, and the viewer gets a picture within 4 s, at least 75%
/// of frames, and never waits a second and a half for the next.
#[test]
pub(super) fn a_stream_fits_a_policed_path() {
    let runs: Vec<_> = [(1_000_000, 7), (2_000_000, 8)]
        .into_iter()
        .map(|(rate, seed)| {
            std::thread::spawn(move || {
                let loss = Loss {
                    average: 0.0,
                    burst: 1.0,
                    policer: Some((rate, rate / 8 / 10)),
                };
                (
                    format!("policed at {} kbit/s", rate / 1000),
                    stream_across(loss, Duration::from_millis(50), 60, 15, seed, true),
                )
            })
        })
        .collect();
    let mut failures = vec![];
    for run in runs {
        let (name, watched) = run.join().unwrap();
        let line = describe(&name, &watched);
        eprintln!("{line}");
        let shown = watched.shown as f64 / watched.sent.max(1) as f64;
        if watched.broken > 0
            || watched
                .first_picture
                .is_none_or(|first| first > Duration::from_secs(4))
            || watched.longest_freeze > Duration::from_millis(1500)
            || shown < 0.75
            || watched.path.feedback == 0
        {
            failures.push(line);
        }
    }
    assert!(
        failures.is_empty(),
        "streams that didn't fit the policer:\n{}",
        failures.join("\n")
    );
}

/// A measurement, not a check: a stream through a policed path at 1, 2 and 4
/// Mbit/s, with the viewer's transport-wide feedback and without it, as before
/// Icebreak sent it. The fake server estimates its leg to the viewer from the
/// feedback and sends the streamer a REMB, as an SFU that forwards one layer
/// can; without feedback it has nothing to estimate from, and the streamer
/// goes by the viewer's receiver reports alone. Run with `--ignored
/// --nocapture`.
#[test]
#[ignore = "a measurement"]
pub(super) fn a_stream_through_a_policer() {
    let mut lines = vec![];
    // Three runs of each, six streams at once.
    for seed in 1..=3u64 {
        let runs: Vec<_> = [1_000_000, 2_000_000, 4_000_000]
            .into_iter()
            .flat_map(|rate| [(rate, false), (rate, true)])
            .map(|(rate, feedback)| {
                std::thread::spawn(move || {
                    let loss = Loss {
                        average: 0.0,
                        burst: 1.0,
                        policer: Some((rate, rate / 8 / 10)),
                    };
                    let name = format!(
                        "policed at {} kbit/s, {}, run {seed}",
                        rate / 1000,
                        if feedback { "feedback" } else { "no feedback" }
                    );
                    let watched = stream_across(
                        loss,
                        Duration::from_millis(50),
                        60,
                        20,
                        seed * 0x5851_f42d + rate,
                        feedback,
                    );
                    (name, watched)
                })
            })
            .collect();
        for run in runs {
            let (name, watched) = run.join().unwrap();
            lines.push(describe(&name, &watched));
        }
    }
    lines.sort();
    for line in lines {
        eprintln!("{line}");
    }
}

/// 1080p60 for 6 s at the 35 Mbit/s cap, on a path that loses nothing and
/// on one that loses 2%: every picture is paced out in time, the viewer
/// keeps up, and the stream stays near the cap on the clean path.
#[test]
pub(super) fn a_stream_at_the_cap_goes_out_paced() {
    let feed = Feed {
        bits_per_pixel: 1.0,
        start_at: MOST_BITRATE.into(),
        at_once: 1,
    };
    for (average, seed) in [(0.0, 11), (0.02, 12)] {
        let loss = Loss {
            average,
            burst: 3.0,
            policer: None,
        };
        let watched = stream_fed(loss, Duration::from_millis(20), 60, 6, seed, true, feed);
        let line = describe("at 35 Mbit/s", &watched);
        eprintln!("{line}");
        assert!(watched.broken == 0, "{line}");
        assert!(watched.shown * 10 >= watched.sent * 8, "{line}");
        assert!(watched.longest_freeze < Duration::from_secs(1), "{line}");
        if average == 0.0 {
            assert_eq!(watched.received.behind, 0, "{line}");
            assert!(watched.targets.iter().all(|&kbps| kbps > 20_000), "{line}");
        }
    }
}

/// A sender handed a dozen pictures at once, as after a stall: those the
/// queue has no room for are skipped before they're encoded, so the viewer
/// gets every picture that was, and no keyframe is made for it beyond the
/// first and the one the fake encoder makes every 3 s.
#[test]
pub(super) fn a_backed_up_stream_skips_pictures_without_keyframes() {
    let feed = Feed {
        at_once: 12,
        ..Feed::default()
    };
    let clean = Loss {
        average: 0.0,
        burst: 1.0,
        policer: None,
    };
    let watched = stream_fed(clean, Duration::from_millis(20), 60, 5, 13, true, feed);
    let line = describe("a dozen at once", &watched);
    eprintln!("{line}");
    assert!(watched.skipped > 0, "{line}");
    assert_eq!(watched.broken, 0, "{line}");
    assert!(watched.shown + 12 >= watched.sent, "{line}");
    // The connection's own, one the viewer may ask for as it joins, and one
    // every 180 pictures encoded.
    assert!(watched.keyframes_sent <= 2 + watched.sent / 180, "{line}");
    assert!(watched.received.keyframe_requests <= 1, "{line}");
}
