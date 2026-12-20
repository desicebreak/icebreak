//! The stream worker lives in `icebreak-media`; this is where it takes the
//! application's TLS and log, which sit above that crate.

pub use icebreak_media::stream_worker::*;

/// Runs this process as a stream worker until its job ends.
pub fn run() -> anyhow::Result<()> {
    install();
    icebreak_media::stream_worker::run()
}

/// Hands the workers the TLS provider and the log of this process. The log
/// does it for the process that starts workers, and [`run`] for the worker.
pub(crate) fn install() {
    set_host(Host {
        init_tls: crate::init_tls,
        configure: crate::logging::configure_worker,
        forward_stderr: crate::logging::forward_worker_stderr,
    });
}
