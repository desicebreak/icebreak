//! This build's own [`BuildInfo`]: the version Cargo.toml names, and the
//! commit, day and release mark `build.rs` passes on. What a build's parts
//! mean is `icebreak_releases`'s.

use icebreak_releases::BuildInfo;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const COMMIT: Option<&str> = option_env!("ICEBREAK_BUILD_COMMIT");
const DATE: Option<&str> = option_env!("ICEBREAK_BUILD_DATE");
const RELEASE: bool = option_env!("ICEBREAK_BUILD_RELEASE").is_some();

/// This build's own.
pub fn current() -> BuildInfo<'static> {
    BuildInfo::new(VERSION, RELEASE, COMMIT, DATE)
}

/// `cargo run` builds only the selected executable. Ask the same Cargo to
/// check the helper for changes before the window can start a plugin.
/// Packaged builds and launches outside this checkout need no toolchain.
#[cfg(feature = "plugins")]
pub fn build_plugin_helper_for_cargo_run() -> anyhow::Result<()> {
    use anyhow::Context;
    use std::env;
    use std::ffi::OsStr;

    if RELEASE
        || env::var_os("CARGO_MANIFEST_DIR").as_deref()
            != Some(OsStr::new(env!("CARGO_MANIFEST_DIR")))
        || env::var_os("CARGO").as_deref() != Some(OsStr::new(env!("CARGO")))
        || env::var_os("ICEBREAK_PLUGINS").is_some()
    {
        return Ok(());
    }
    // Keep --target-dir and custom profiles such as fast and measure.
    let exe = env::current_exe()?;
    let dir = exe.parent().context("missing Cargo profile directory")?;
    let target = dir.parent().context("missing Cargo target directory")?;
    let profile = dir.file_name().context("missing Cargo profile")?;
    let profile = if profile == "debug" {
        OsStr::new("dev")
    } else {
        profile
    };

    // Cargo sets the app's package metadata for `run`. Passing it back to
    // Cargo invalidates build scripts that track these variables (ring).
    let mut cargo = std::process::Command::new(env!("CARGO"));
    for (key, _) in env::vars_os() {
        if key
            .to_str()
            .is_some_and(|k| k.starts_with("CARGO_PKG_") || k.starts_with("CARGO_MANIFEST_"))
        {
            cargo.env_remove(key);
        }
    }
    let status = cargo
        .env_remove("OUT_DIR")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "build",
            "--locked",
            "--bin",
            "icebreak-plugins",
            "--profile",
        ])
        .arg(profile)
        .arg("--target-dir")
        .arg(target)
        .status()
        .context("could not start Cargo for the plugin helper")?;
    anyhow::ensure!(
        status.success(),
        "could not build the plugin helper ({status})"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_build_describes_itself() {
        let info = current();
        assert!(info.summary().starts_with("Icebreak v"));
        assert!(info.summary().contains(info.channel().label()));
    }
}
