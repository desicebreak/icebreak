//! Windows's and macOS's own voices, through the `tts` crate.

use std::time::{Duration, Instant};

use super::{SpeechError, Voice};

/// How long a voice may take to say it has started.
const GRACE: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct System {
    /// Opened at the first message, on the thread that speaks.
    tts: Option<tts::Tts>,
    asked: Option<Instant>,
    started: bool,
}

impl Voice for System {
    fn speak(&mut self, text: &str) -> Result<(), SpeechError> {
        if self.tts.is_none() {
            let tts = tts::Tts::default().map_err(|error| {
                tracing::warn!(%error, "no system voice");
                SpeechError::Unavailable
            })?;
            self.tts = Some(tts);
        }
        if let Some(tts) = &mut self.tts {
            tts.speak(text, true).map_err(|error| {
                tracing::warn!(%error, "the system voice didn't take a message");
                SpeechError::Failed
            })?;
        }
        self.asked = Some(Instant::now());
        self.started = false;
        Ok(())
    }

    fn stop(&mut self) {
        if let Some(tts) = &mut self.tts
            && let Err(error) = tts.stop()
        {
            tracing::warn!(%error, "the system voice didn't stop");
        }
    }

    fn finished(&mut self, wait: Duration) -> bool {
        std::thread::sleep(wait);
        let speaking = self
            .tts
            .as_ref()
            .is_some_and(|tts| tts.is_speaking().unwrap_or(false));
        self.started |= speaking;
        !speaking && (self.started || self.asked.is_none_or(|asked| asked.elapsed() > GRACE))
    }
}
