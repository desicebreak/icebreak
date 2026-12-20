//! Memory of Icebreak's own sounds, as `docs/measurements/README.md` counts
//! it: the private anonymous memory of the process. Run by hand, on the
//! system's sound server:
//!
//! ```text
//! ICEBREAK_TEST_AUDIO=1 cargo test --profile measure -p icebreak-core \
//!     audio_io::measure -- --ignored --nocapture
//! ```

use std::{sync::Arc, time::Duration};

/// Kilobytes of anonymous memory this process holds.
fn anonymous_kb() -> u64 {
    std::fs::read_to_string("/proc/self/smaps_rollup")
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("Anonymous:"))
        .and_then(|rest| rest.trim().strip_suffix("kB"))
        .and_then(|kb| kb.trim().parse().ok())
        .unwrap()
}

/// Plays a second of silence through the path a sound takes, several times
/// over, and reports the memory before, at its highest while playing, and
/// after, with the threads gone.
#[test]
#[ignore = "needs ICEBREAK_TEST_AUDIO and a sound server; reads real memory"]
fn a_sound_holds_no_memory_after_it_plays() {
    let silence: Arc<[i16]> = vec![0; super::RATE as usize * 2].into();
    let play = || crate::sounds::play_decoded(silence.clone(), 1.0, None);
    // One sound first, so libraries load what they keep for good.
    play();
    std::thread::sleep(Duration::from_millis(1800));
    let before = anonymous_kb();
    let mut peak = before;
    for round in 0..40 {
        play();
        for _ in 0..8 {
            std::thread::sleep(Duration::from_millis(150));
            peak = peak.max(anonymous_kb());
        }
        eprintln!("round {round}: {} kB", anonymous_kb());
    }
    std::thread::sleep(Duration::from_millis(1800));
    let after = anonymous_kb();
    eprintln!(
        "backend {:?}: before {before} kB, peak {peak} kB (+{} kB), after {after} kB ({:+} kB)",
        std::env::var("ICEBREAK_AUDIO").unwrap_or_default(),
        peak - before,
        after as i64 - before as i64
    );
}
