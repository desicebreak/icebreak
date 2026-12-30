//! Whether the microphone keeps up on a device: runs a call's own chain on
//! its microphone and reports the sound lost, how long each 20 ms took, and
//! what cpal said went wrong. It keeps and prints no sound. Run by hand, on
//! a phone too, where the test's program runs from `adb shell`:
//!
//! ```text
//! ICEBREAK_TEST_AUDIO=1 cargo test --profile measure -p icebreak-audio \
//!     --features discord microphone::measure -- --ignored --nocapture
//! ```
//!
//! `ICEBREAK_TEST_SECONDS` is how long each part lasts, and
//! `ICEBREAK_TEST_LOAD` how many threads keep the processor busy meanwhile.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use super::Chain;
use crate::audio_io::{Input, RATE, raise_capture_priority};

fn number(name: &str, otherwise: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(otherwise)
}

/// Captures as a call does, for `lasting`, and prints what came of it.
fn capture(how: &str, raised: bool, lasting: Duration) {
    if raised {
        raise_capture_priority();
    }
    let block = Duration::from_millis(10);
    let mut microphone = Input::<i16>::open(None, "Test", RATE, 1, block).unwrap();
    let mut chain = Chain::new(2, None);
    // The first pairs load the suppressor and wait for the device.
    for _ in 0..50 {
        chain.pair(1, |block| microphone.read(block).unwrap(), |_| {});
    }
    let started = Instant::now();
    let mut heard = Duration::ZERO;
    let mut took = Vec::new();
    let mut late = Duration::ZERO;
    // A phone gives a program it won't let listen silence, which costs the
    // suppressor nothing, so the times count only while there's sound.
    let (mut silent, mut peak) = (0u32, 0u16);
    // A millisecond or more of nothing amid sound is sound that went missing.
    let (mut zeros, mut gaps) = (0usize, 0u32);
    while started.elapsed() < lasting {
        let pair = Instant::now();
        let mut waited = Duration::ZERO;
        let read = |block: &mut [i16]| {
            let reading = Instant::now();
            microphone.read(block).unwrap();
            waited += reading.elapsed();
            let loudest = block.iter().map(|sample| sample.unsigned_abs()).max();
            peak = peak.max(loudest.unwrap_or(0));
            silent += u32::from(loudest == Some(0));
            for sample in block.iter() {
                if *sample == 0 {
                    zeros += 1;
                } else {
                    gaps += u32::from((RATE as usize / 1000..RATE as usize / 5).contains(&zeros));
                    zeros = 0;
                }
            }
        };
        chain.pair(1, read, |_| {});
        took.push(pair.elapsed() - waited);
        late = late.max(waited);
        heard += block * 2;
    }
    let lost = started.elapsed().saturating_sub(heard);
    took.sort();
    let at = |share: usize| took[(took.len() - 1) * share / 100].as_micros() as f32 / 1000.0;
    let over = took.iter().filter(|took| **took > block * 2).count();
    println!(
        "{how}: lost {lost:?} of {lasting:?}; 20 ms took {:.1} ms at the median, {:.1} at 99%, \
         {:.1} at most, {over} of {} too long; longest wait {late:?}; {silent} of {} blocks silent, \
         {gaps} gaps, peak {peak}",
        at(50),
        at(99),
        at(100),
        took.len(),
        took.len() * 2,
    );
}

#[test]
#[ignore = "needs ICEBREAK_TEST_AUDIO and a microphone; run it by hand"]
fn the_microphone_keeps_up() {
    if std::env::var_os("ICEBREAK_TEST_AUDIO").is_none() {
        return;
    }
    let _ = tracing_subscriber::fmt()
        .with_env_filter("icebreak_audio=debug")
        .with_ansi(false)
        .try_init();
    let lasting = Duration::from_secs(number("ICEBREAK_TEST_SECONDS", 10));
    let done = Arc::new(AtomicBool::new(false));
    let load: Vec<_> = (0..number("ICEBREAK_TEST_LOAD", 0))
        .map(|_| {
            let done = done.clone();
            std::thread::spawn(move || {
                while !done.load(Ordering::Relaxed) {
                    std::hint::spin_loop();
                }
            })
        })
        .collect();
    // Each on a thread of its own, whose priority ends with it.
    for (how, raised) in [("normal priority", false), ("raised priority", true)] {
        std::thread::spawn(move || capture(how, raised, lasting))
            .join()
            .unwrap();
    }
    done.store(true, Ordering::Relaxed);
    for thread in load {
        thread.join().unwrap();
    }
}
