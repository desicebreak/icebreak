//! Icebreak on a phone: the Rune window (`icebreak-rune`) with all three networks and none
//! of the desktop around it, no tray, plugins, updater or second instance.
//! Android loads this crate as a shared library whose entry [`android`]
//! exports; docs/building.md#android says how it's packaged. On iOS it is a
//! program of its own, `src/main.rs`, which starts [`ios`];
//! docs/building.md#ios says how it's bundled.
//!
//! The platform's shell calls [`run`] once it has a window, with the folder
//! the app may keep its data in.

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
mod android_background;
#[cfg(target_os = "android")]
mod android_call;
#[cfg(target_os = "android")]
mod android_screen;
#[cfg(target_os = "android")]
mod android_talks;
#[cfg(any(target_os = "android", test))]
mod call_state;
#[cfg(target_os = "ios")]
pub mod ios;
#[cfg(target_os = "ios")]
mod ios_page;
mod phone;
mod secrets;
#[cfg(target_os = "android")]
mod share;
#[cfg(any(target_os = "android", all(test, unix)))]
mod tls_keys;
mod updates;
#[cfg(target_os = "android")]
mod voice_streams;

use std::{path::PathBuf, sync::Arc};

use anyhow::Context;
use icebreak_protocol::{backend::Network, runtime::BackgroundRuntime};
use icebreak_releases::BuildInfo;
use icebreak_rune::{Build, Options};

use crate::updates::PhoneUpdates;

/// Which build this is. `scripts/build-android` and `scripts/build-ios` pass
/// on Icebreak's version (this crate's own is not it), the commit and its
/// day, and whether they are making a release's files.
fn build_info() -> BuildInfo<'static> {
    BuildInfo::new(
        option_env!("ICEBREAK_VERSION").unwrap_or(env!("CARGO_PKG_VERSION")),
        option_env!("ICEBREAK_RELEASE").is_some_and(|release| !release.is_empty()),
        option_env!("ICEBREAK_COMMIT"),
        option_env!("ICEBREAK_COMMIT_DATE"),
    )
}

/// The update notice, unless what installed this copy updates it.
fn phone_updates(runtime: &Arc<BackgroundRuntime>) -> Option<PhoneUpdates> {
    #[cfg(target_os = "android")]
    if updates::updated_by(&android::installer()) {
        return None;
    }
    Some(PhoneUpdates::new(runtime.clone(), build_info()))
}

/// Opens the window and runs until Icebreak quits, keeping its data in `root`.
pub fn run(root: PathBuf) -> anyhow::Result<()> {
    icebreak_core::init_tls()?;
    icebreak_core::chat::register(Arc::new([
        // The first is what the sign-in screen offers.
        Arc::new(icebreak_discord_text::network::DiscordNetwork) as Arc<dyn Network>,
        Arc::new(icebreak_matrix::chat::MatrixNetwork),
        Arc::new(icebreak_fluxer::network::FluxerNetwork),
    ]));
    // A captcha's page shows over the window and closes once it's answered.
    icebreak_discord_api::captcha::on_close(phone::close_page);
    let runtime = Arc::new(BackgroundRuntime::new().context("could not start background workers")?);
    // Before anything reads a login: `keyring` has no store on a phone.
    icebreak_model::secrets::install(Box::new(secrets::Keystore::system()));
    icebreak_core::prepare(&root);
    let build = build_info();
    let desktop = phone::Phone {
        updates: phone_updates(&runtime),
    };
    icebreak_rune::run(
        runtime,
        root,
        Options {
            preview: false,
            rune_args: Vec::new(),
            gpu: None,
            desktop: Arc::new(desktop),
            background: false,
            open_link: None,
            default_theme: false,
            theme_dev: None,
            build: Build {
                version: build.version().to_owned(),
                headline: build.headline(),
                channel: build.channel().label(),
                details: build.details(),
                tone: build.channel().tone(),
                summary: format!("{} (mobile)", build.summary()),
            },
        },
    )?;
    Ok(())
}
