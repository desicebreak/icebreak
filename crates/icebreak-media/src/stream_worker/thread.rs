//! The worker on a thread of this process, for Android and iOS, where an app
//! can't start a process of its own program. Jobs, controls and reports
//! cross channels, and the frames are memory both sides hold.
//!
//! A thread can't be killed, so a job ends by itself once told to stop: it
//! looks between frames, and no wait in it goes unbounded. A panic ends the
//! job, which the UI hears as the worker failing, and nothing else.

use std::{panic::AssertUnwindSafe, thread::JoinHandle};

use super::{worker::STOP_WAIT, *};

/// A worker running on a thread. Dropping it stops the job.
pub(super) struct Thread {
    controls: Option<channel::Sender<Control>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// Runs `job`, its frames going to `writer` and its reports to `relay`.
pub(super) fn start(job: Job, writer: Option<Writer>, relay: Relay) -> Result<Thread> {
    run(relay, move |controls, stop, report| {
        serve::work(job, writer, controls, stop, report);
    })
}

/// Runs `body` as a worker's job.
pub(super) fn run(
    mut relay: Relay,
    body: impl FnOnce(channel::Receiver<Control>, &AtomicBool, &mut dyn FnMut(Report)) + Send + 'static,
) -> Result<Thread> {
    let (controls, received) = channel::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    // The caller's, so a test's logger hears this thread too.
    let dispatch = tracing::dispatcher::get_default(Clone::clone);
    let thread = std::thread::Builder::new()
        .name("icebreak-stream-worker".into())
        .spawn(move || {
            let _logging = tracing::dispatcher::set_default(&dispatch);
            // Unwinding drops what the job holds: connections, sound and
            // the threads it started.
            let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| {
                body(received, &stopped, &mut |report| {
                    relay.report(report);
                });
            }));
            relay.gone(|| match outcome {
                Ok(()) => "returned".into(),
                Err(panic) => format!("panicked: {}", words(panic.as_ref())),
            });
        })
        .context("could not start the stream worker")?;
    Ok(Thread {
        controls: Some(controls),
        stop,
        thread: Some(thread),
    })
}

/// What a panic said.
fn words(panic: &(dyn std::any::Any + Send)) -> &str {
    panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("without a message")
}

impl Thread {
    pub(super) fn tell(&mut self, control: &Control) -> Result<()> {
        self.controls
            .as_ref()
            .and_then(|controls| controls.send(control.clone()).ok())
            .context("the stream worker has stopped")
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.controls = None;
        let Some(thread) = self.thread.take() else {
            return;
        };
        // The job checks for the stop between frames.
        let deadline = Instant::now() + STOP_WAIT;
        while !thread.is_finished() {
            if Instant::now() >= deadline {
                // It ends by itself once what it waits on returns.
                tracing::warn!("the stream worker didn't stop; leaving it to finish");
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        // Its panics are caught inside it.
        let _ = thread.join();
    }
}
