//! Icebreak's application state and native network services, independent of the UI.
//! The networks are the program's: it registers each it carries
//! ([`chat::register`]), and the backend starts them.
// Matrix sync's encrypted-event futures exceed rustc's default trait depth.
#![recursion_limit = "256"]

pub mod application;
pub mod backend;
pub mod chat;
pub mod cli;
mod data_directory;
pub use application::{install, new_application};
pub use data_directory::{default_directory, pictures_directory, set_default_directory};
pub mod layout_file;
pub mod legacy;
pub mod logging;
pub mod voice;
pub mod zoom;

/// Install the TLS provider before starting Matrix or calling services. A
/// later call gives the first one's answer: a phone runs the app's start again
/// in the same process when Android makes it a new activity.
pub fn init_tls() -> anyhow::Result<()> {
    static INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    INSTALLED
        .get_or_init(|| {
            rustls::crypto::aws_lc_rs::default_provider()
                .install_default()
                .is_ok()
        })
        .then_some(())
        .ok_or_else(|| anyhow::anyhow!("could not initialize the TLS provider"))
}

/// Readies Icebreak's folder `root` for the networks the program
/// registered, before any session starts. A missing `root` is made readable
/// only by its owner first, as the Matrix session store asks of it; the
/// networks' caches would otherwise make it with the default permissions.
pub fn prepare(root: &std::path::Path) {
    let mut folder = std::fs::DirBuilder::new();
    folder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
    if let Err(error) = folder.create(root) {
        tracing::warn!(%error, "could not create the data folder");
    }
    for network in chat::registered().iter() {
        network.prepare(root);
    }
}

/// Checks the native libraries of each network the program registered link
/// and work, without a session, network request or audio device.
pub async fn check_build() {
    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    for network in chat::registered().iter() {
        network.check_build();
    }
}
