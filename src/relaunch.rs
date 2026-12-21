//! Starting Icebreak again in a new process: after an update, or for a
//! restart from Settings or the tray.

use anyhow::{Context, Result};

/// The window system allows one renderer per process, so a changed renderer
/// setting, or an update, continues in a new process after this one released
/// its session and runtime. `arguments` are
/// [`Start::restart_arguments`](crate::Start::restart_arguments).
pub fn relaunch(arguments: &[String]) -> Result<()> {
    let program = std::env::current_exe().context("could not find Icebreak to restart it")?;
    relaunch_program(&program, arguments)
}

/// [`relaunch`] with another file, such as the AppImage an update replaced the
/// running one with, whose old path inside its mount is gone.
pub fn relaunch_program(program: &std::path::Path, arguments: &[String]) -> Result<()> {
    let mut command = std::process::Command::new(program);
    command.args(arguments);
    #[cfg(feature = "plugins")]
    if icebreak_app_state::plugins::safe_mode() {
        command.arg(crate::NO_PLUGINS);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec()).context("could not restart Icebreak")
    }
    #[cfg(not(unix))]
    {
        // Waiting for the replacement would keep this process and its stopped
        // window alive until the new client closes.
        command.spawn().context("could not restart Icebreak")?;
        std::process::exit(0);
    }
}
