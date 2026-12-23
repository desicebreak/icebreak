//! iOS's entry: the program `scripts/build-ios` bundles (`src/main.rs`) calls
//! [`start`] on its main thread, which Rune hands to UIKit. The data is kept in
//! the app's sandbox, under `Library/Application Support`, and the logins in
//! the Keychain (`secrets`). The log goes to standard error, which
//! `simctl launch --console-pty` and Xcode show.

/// Opens the window and runs until iOS ends the process.
pub fn start() {
    icebreak_core::logging::init_to_stderr();
    let root = match icebreak_core::default_directory() {
        Ok(root) => root,
        Err(error) => {
            tracing::error!("{error:#}");
            return;
        }
    };
    // Before iOS has finished launching the app, or the tap on a notification
    // that launched it goes unheard.
    rune_notify::prepare();
    if let Err(error) = crate::run(root) {
        tracing::error!("Icebreak stopped: {error:#}");
    }
}
