//! A worker's reports on their way to the UI, whichever way they come.

use super::*;

/// Passes one worker's reports on, keeps what a share found for the next,
/// and speaks for a worker that ends without saying why.
pub(super) struct Relay {
    reports: mpsc::UnboundedSender<Report>,
    last: Last,
    /// A share's GPU: what encodes there is kept for the next share, or
    /// forgotten if this one fails.
    share_gpu: Option<Option<GpuTarget>>,
    /// What the UI says of a worker that's lost.
    unexpected: &'static str,
    ended: bool,
}

impl Relay {
    pub(super) fn new(job: &Job) -> (Self, mpsc::UnboundedReceiver<Report>) {
        let (reports, receiver) = mpsc::unbounded_channel();
        let relay = Self {
            reports,
            last: Last::new(job),
            share_gpu: match job {
                Job::Share { gpu, .. } => Some(gpu.clone()),
                _ => None,
            },
            unexpected: match job {
                Job::Play { .. } => "The video stopped unexpectedly.",
                Job::Cameras { .. } => "Camera video stopped unexpectedly.",
                _ => "Screen sharing stopped unexpectedly.",
            },
            ended: false,
        };
        (relay, receiver)
    }

    /// Takes one report; false once the UI has stopped listening.
    pub(super) fn report(&mut self, report: Report) -> bool {
        match report {
            Report::Engines(found) => {
                if let Some(gpu) = &self.share_gpu {
                    engines::remember(gpu.clone(), found);
                }
                true
            }
            report => {
                if self.share_gpu.is_some() && matches!(report, Report::Ended { error: Some(_) }) {
                    engines::forget();
                }
                self.ended |= matches!(report, Report::Ended { .. });
                self.last.saw(&report);
                self.reports.send(report).is_ok()
            }
        }
    }

    /// The worker has finished, `how` it went for the log: unless it said
    /// why itself, the UI hears that it stopped unexpectedly.
    pub(super) fn gone(&self, how: impl FnOnce() -> String) {
        if self.ended {
            return;
        }
        if self.share_gpu.is_some() {
            engines::forget();
        }
        self.last.log(how());
        let _ = self.reports.send(Report::Ended {
            error: Some(self.unexpected.into()),
        });
    }
}

/// What a worker's reports last said about its job, to log if it ends
/// without saying why.
struct Last {
    job: &'static str,
    /// The encoder's engine and codec, once a share reports how it goes out.
    encoder: Option<(String, String)>,
    /// The size reported, or the size the job fits in until one is.
    size: (u32, u32),
    reported: bool,
}

impl Last {
    fn new(job: &Job) -> Self {
        Self {
            job: job.kind(),
            encoder: None,
            size: job.bounds(),
            reported: false,
        }
    }

    fn saw(&mut self, report: &Report) {
        match report {
            Report::Sharing { width, height } | Report::Opened { width, height, .. } => {
                (self.size, self.reported) = ((*width, *height), true);
            }
            Report::Sending(stats) => {
                (self.size, self.reported) = ((stats.width, stats.height), true);
                self.encoder = Some((stats.engine.clone(), stats.codec.clone()));
            }
            _ => {}
        }
    }

    /// Warns that the worker ended without a [`Report::Ended`], and how.
    /// What a worker process wrote to standard error before that is already
    /// in the log, through the host's `forward_stderr`.
    fn log(&self, exit: String) {
        let (width, height) = self.size;
        let (engine, codec) = self
            .encoder
            .as_ref()
            .map_or(("unknown", "unknown"), |(engine, codec)| {
                (engine.as_str(), codec.as_str())
            });
        let size = if self.reported {
            format!("{width}x{height}")
        } else {
            format!("up to {width}x{height}")
        };
        tracing::warn!(
            job = self.job,
            engine,
            codec,
            size,
            exit,
            "the stream worker ended without saying why"
        );
    }
}
