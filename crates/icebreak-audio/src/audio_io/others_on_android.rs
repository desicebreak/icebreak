//! The other apps' sound on Android, which it gives with the screen the
//! person shares: only Java records it, so the app's side of a share starts
//! and stops that ([`set_screen_sound`]) and hands over what it hears
//! ([`screen_sound`]).

use std::{
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

use anyhow::{Context, Result, ensure};

use super::{Hear, Heard};

/// How soon recording ends once it's told to.
const LOOK_EVERY: Duration = Duration::from_millis(50);
/// The one source there is: Android mixes the apps itself.
const SOURCE: u32 = 0;

/// Starts recording, or stops: false where it couldn't start.
static RECORD: OnceLock<fn(bool) -> bool> = OnceLock::new();
/// Where the sound goes, while it's recorded.
static HEAR: Mutex<Option<Hear>> = Mutex::new(None);

/// Gives the shares the app's way to record; the first call stays.
pub fn set_screen_sound(record: fn(bool) -> bool) {
    let _ = RECORD.set(record);
}

/// Sound of the other apps, interleaved stereo at [`super::RATE`].
pub fn screen_sound(samples: &[f32]) {
    if let Some(hear) = &mut *HEAR.lock().unwrap_or_else(PoisonError::into_inner) {
        hear(Heard::Samples {
            source: SOURCE,
            samples,
        });
    }
}

fn hear(next: Option<Hear>) {
    *HEAR.lock().unwrap_or_else(PoisonError::into_inner) = next;
}

pub(super) fn others(mut heard: Hear, stop: Arc<AtomicBool>) -> Result<JoinHandle<()>> {
    let record = *RECORD.get().context("no way to this phone's sound")?;
    heard(Heard::Started {
        source: SOURCE,
        process: None,
    });
    hear(Some(heard));
    if !record(true) {
        hear(None);
    }
    ensure!(
        HEAR.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some(),
        "Android gives other apps' sound from Android 10, with the microphone allowed"
    );
    std::thread::Builder::new()
        .name("icebreak-screen-sound".into())
        .spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(LOOK_EVERY);
            }
            record(false);
            hear(None);
        })
        .inspect_err(|_| {
            record(false);
            hear(None);
        })
        .context("could not start recording the other apps")
}
