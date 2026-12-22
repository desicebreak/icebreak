//! Reading text aloud in the system's voice, on a thread of its own: Speech
//! Dispatcher over its socket on Linux, the system's speech on Windows and
//! macOS. Under `test-fixtures` the voice is a silent stand-in.

use std::{
    sync::mpsc::{Receiver, Sender, TryRecvError, channel},
    thread::JoinHandle,
    time::Duration,
};

#[cfg(all(target_os = "linux", any(test, not(feature = "test-fixtures"))))]
mod linux;
#[cfg(all(any(windows, target_os = "macos"), not(feature = "test-fixtures")))]
mod system;

/// How often the thread looks whether a reading has ended.
const POLL: Duration = Duration::from_millis(100);

/// Why a text wasn't read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeechError {
    /// There is no speech service to read with.
    Unavailable,
    /// The service is there and didn't take the text.
    Failed,
}

/// What reads: one text at a time.
pub trait Voice {
    fn speak(&mut self, text: &str) -> Result<(), SpeechError>;
    fn stop(&mut self);
    /// Waits up to `wait` for the reading to end; true once it has.
    fn finished(&mut self, wait: Duration) -> bool;
}

enum Order {
    Speak(u64, String),
    Stop,
}

/// Reads one text at a time, a new one replacing the one being read.
/// Dropping it stops the reading.
pub struct Speaker {
    orders: Option<Sender<Order>>,
    thread: Option<JoinHandle<()>>,
}

impl Speaker {
    /// A speaker in the system's voice. `ended` hears the number of each
    /// reading that ends by itself or can't start.
    pub fn new(ended: impl Fn(u64, Result<(), SpeechError>) + Send + 'static) -> Self {
        Self::with_voice(system_voice, ended)
    }

    /// As `new`, reading with the voice `open` makes on the speaker's thread.
    pub fn with_voice<V: Voice>(
        open: impl FnOnce() -> V + Send + 'static,
        ended: impl Fn(u64, Result<(), SpeechError>) + Send + 'static,
    ) -> Self {
        let (orders, heard) = channel();
        let thread = std::thread::Builder::new()
            .name("speech".into())
            .spawn(move || run(open(), &heard, &ended))
            .inspect_err(|error| tracing::warn!(%error, "no speech thread"))
            .ok();
        Self {
            orders: Some(orders),
            thread,
        }
    }

    /// Reads `text`, as the reading numbered `id`.
    pub fn speak(&self, id: u64, text: String) {
        self.order(Order::Speak(id, text));
    }

    pub fn stop(&self) {
        self.order(Order::Stop);
    }

    fn order(&self, order: Order) {
        if let Some(orders) = &self.orders {
            // The thread is gone only when it couldn't start, as logged.
            let _ = orders.send(order);
        }
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.orders = None;
        // Joined so that the service is told to stop before the app goes.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    mut voice: impl Voice,
    orders: &Receiver<Order>,
    ended: &impl Fn(u64, Result<(), SpeechError>),
) {
    let mut reading = None;
    loop {
        let order = match reading {
            None => match orders.recv() {
                Ok(order) => order,
                Err(_) => break,
            },
            Some(id) => match orders.try_recv() {
                Ok(order) => order,
                Err(TryRecvError::Disconnected) => break,
                Err(TryRecvError::Empty) => {
                    if voice.finished(POLL) {
                        reading = None;
                        ended(id, Ok(()));
                    }
                    continue;
                }
            },
        };
        if reading.take().is_some() {
            voice.stop();
        }
        if let Order::Speak(id, text) = order {
            match voice.speak(&text) {
                Ok(()) => reading = Some(id),
                Err(error) => ended(id, Err(error)),
            }
        }
    }
    if reading.is_some() {
        voice.stop();
    }
}

#[cfg(all(target_os = "linux", not(feature = "test-fixtures")))]
fn system_voice() -> linux::Dispatcher {
    linux::Dispatcher::default()
}

#[cfg(all(any(windows, target_os = "macos"), not(feature = "test-fixtures")))]
fn system_voice() -> system::System {
    system::System::default()
}

#[cfg(all(
    not(any(target_os = "linux", windows, target_os = "macos")),
    not(feature = "test-fixtures")
))]
fn system_voice() -> NoVoice {
    NoVoice
}

#[cfg(all(
    not(any(target_os = "linux", windows, target_os = "macos")),
    not(feature = "test-fixtures")
))]
struct NoVoice;

#[cfg(all(
    not(any(target_os = "linux", windows, target_os = "macos")),
    not(feature = "test-fixtures")
))]
impl Voice for NoVoice {
    fn speak(&mut self, _: &str) -> Result<(), SpeechError> {
        Err(SpeechError::Unavailable)
    }
    fn stop(&mut self) {}
    fn finished(&mut self, _: Duration) -> bool {
        true
    }
}

#[cfg(feature = "test-fixtures")]
fn system_voice() -> Silent {
    Silent
}

/// Reads nothing aloud, and goes on until it's stopped.
#[cfg(feature = "test-fixtures")]
struct Silent;

#[cfg(feature = "test-fixtures")]
impl Voice for Silent {
    fn speak(&mut self, _: &str) -> Result<(), SpeechError> {
        Ok(())
    }
    fn stop(&mut self) {}
    fn finished(&mut self, wait: Duration) -> bool {
        std::thread::sleep(wait);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, Sender, channel};

    /// Says what it was told; its reading ends when `end` sends.
    struct StandIn {
        told: Sender<String>,
        end: Receiver<()>,
    }

    impl Voice for StandIn {
        fn speak(&mut self, text: &str) -> Result<(), SpeechError> {
            let _ = self.told.send(format!("speak {text}"));
            if text == "refused" {
                return Err(SpeechError::Failed);
            }
            Ok(())
        }
        fn stop(&mut self) {
            let _ = self.told.send("stop".into());
        }
        fn finished(&mut self, wait: Duration) -> bool {
            self.end.recv_timeout(wait).is_ok()
        }
    }

    #[test]
    fn reads_one_text_at_a_time_and_stops_when_dropped() {
        let (told, heard) = channel();
        let (end, ends) = channel();
        let (ended, reports) = channel();
        let speaker = Speaker::with_voice(
            move || StandIn { told, end: ends },
            move |id, result| {
                let _ = ended.send((id, result));
            },
        );
        let next = || heard.recv_timeout(Duration::from_secs(5)).unwrap();
        speaker.speak(1, "one".into());
        speaker.speak(2, "two".into());
        assert_eq!([next(), next(), next()], ["speak one", "stop", "speak two"]);
        end.send(()).unwrap();
        let report = reports.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(report, (2, Ok(())));
        speaker.speak(3, "refused".into());
        assert_eq!(next(), "speak refused");
        let report = reports.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(report, (3, Err(SpeechError::Failed)));
        // Nothing is being read, so there's nothing to stop.
        speaker.stop();
        speaker.speak(4, "four".into());
        assert_eq!(next(), "speak four");
        drop(speaker);
        assert_eq!(next(), "stop");
    }
}
