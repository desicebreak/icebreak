//! Go Live's and the video player's process, `icebreak --stream-worker`. The
//! worker lives in `icebreak-media`; this program gives it its TLS provider
//! and log, which sit above that crate.

use icebreak_core::{init_tls, logging};
pub use icebreak_media::stream_worker::ARGUMENT;
use icebreak_media::stream_worker::{Host, set_host};

/// Runs this process as a stream worker until its job ends.
pub fn run() -> anyhow::Result<()> {
    install();
    icebreak_media::stream_worker::run()
}

/// Hands the workers the TLS provider and the log of this process. The log
/// does it for the process that starts workers, and [`run`] for the worker.
pub fn install() {
    set_host(Host {
        init_tls,
        configure: logging::configure_worker,
        forward_stderr: logging::forward_worker_stderr,
    });
}
