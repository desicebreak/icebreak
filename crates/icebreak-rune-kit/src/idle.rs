//! How long since anyone used the computer, where Rune can't say. Rune's
//! `rune::power::system_idle_time` is the first choice on every platform:
//! Windows' `GetLastInputInfo`, macOS' CoreGraphics, and on Linux GNOME's
//! `org.gnome.Mutter.IdleMonitor` or `org.freedesktop.ScreenSaver`. It has
//! nothing on the rest of Linux (sway, Hyprland, COSMIC and the like, and
//! plain X11), where the root crate's `Desktop::system_idle` still reads the
//! compositor's `ext-idle-notify-v1` or the X11 screensaver extension. That
//! reading may wait on the display or the bus (its first one opens the
//! connection), so it is asked on the blocking pool and the window looks
//! again shortly, instead of waiting for it.
//!
//! Elsewhere there is nothing to fall back on, and the window's own input
//! decides, as it does where nothing answers.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use icebreak_protocol::{
    desktop::Desktop,
    runtime::{BackgroundRuntime, BackgroundTask},
};

/// Whether this platform has a reading beyond Rune's.
pub const APPLIES: bool = cfg!(target_os = "linux");

/// How soon the window looks again for an answer being waited on.
pub const AGAIN: f64 = 0.25;

/// What asking the desktop came to.
pub enum Reading {
    /// The answer isn't in yet.
    Pending,
    /// The desktop's answer: none where it can't tell either.
    Idle(Option<Duration>),
}

#[derive(Default)]
pub struct Fallback {
    /// The answer once it is in: none until then.
    answer: Arc<Mutex<Option<Option<Duration>>>>,
    /// The task asking, which stops if dropped before it starts.
    asking: Option<BackgroundTask<()>>,
}

impl Fallback {
    /// Asks the desktop for the time since anyone used the computer, once
    /// at a time, and gives its answer when it is in.
    pub fn read(&mut self, desktop: &Arc<dyn Desktop>, runtime: &BackgroundRuntime) -> Reading {
        let mut answer = self.answer.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(idle) = answer.take() {
            self.asking = None;
            return Reading::Idle(idle);
        }
        drop(answer);
        if self.asking.is_none() {
            let (desktop, answer) = (desktop.clone(), self.answer.clone());
            self.asking = Some(runtime.spawn_blocking(move || {
                let idle = desktop.system_idle();
                *answer.lock().unwrap_or_else(PoisonError::into_inner) = Some(idle);
            }));
        }
        Reading::Pending
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    struct Idle(Option<Duration>);

    impl Desktop for Idle {
        fn system_idle(&self) -> Option<Duration> {
            self.0
        }
    }

    fn ask(idle: Option<Duration>) -> Option<Duration> {
        let runtime = BackgroundRuntime::new().expect("a Tokio runtime");
        let desktop: Arc<dyn Desktop> = Arc::new(Idle(idle));
        let mut fallback = Fallback::default();
        let started = Instant::now();
        loop {
            match fallback.read(&desktop, &runtime) {
                Reading::Idle(idle) => return idle,
                Reading::Pending => {
                    assert!(started.elapsed() < Duration::from_secs(5), "no answer");
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
    }

    #[test]
    fn the_desktops_reading_comes_in_off_the_callers_thread() {
        assert_eq!(
            ask(Some(Duration::from_secs(42))),
            Some(Duration::from_secs(42))
        );
    }

    #[test]
    fn a_desktop_that_cannot_tell_answers_none() {
        assert_eq!(ask(None), None);
    }

    #[test]
    fn the_next_look_asks_again() {
        let runtime = BackgroundRuntime::new().expect("a Tokio runtime");
        let desktop: Arc<dyn Desktop> = Arc::new(Idle(Some(Duration::from_secs(1))));
        let mut fallback = Fallback::default();
        let started = Instant::now();
        let mut answers = 0;
        while answers < 2 {
            if let Reading::Idle(Some(_)) = fallback.read(&desktop, &runtime) {
                answers += 1;
            }
            assert!(started.elapsed() < Duration::from_secs(5), "no answer");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
