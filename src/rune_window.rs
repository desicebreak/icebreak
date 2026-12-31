//! The Rune window (`crates/icebreak-rune`), Icebreak's desktop window
//! (docs/client/rune.md). It takes the desktop (`desktop::Shell`): updates
//! and what Rune doesn't give; as it ends, Icebreak restarts or finishes an
//! update as the window's end asks.

use std::{path::PathBuf, sync::Arc};

use icebreak_protocol::runtime::BackgroundRuntime;

use crate::{Start, build_info, desktop::Shell, finish_update, relaunch};

/// Makes this start the data folder's only Icebreak before anything opens,
/// through Rune's single instance: false when another runs
/// there and took this start, so `main` ends. `alone` is false where Settings
/// allows more windows.
pub fn claim(root: &std::path::Path, alone: bool) -> bool {
    icebreak_rune::claim_instance(crate::APP_ID, root, alone)
}

/// Runs the window until Icebreak quits. `--renderer`, if given, chooses
/// how it draws this once; otherwise its setting does, the GPU by default.
pub fn run(
    runtime: Arc<BackgroundRuntime>,
    root: PathBuf,
    preview: bool,
    start: &Start<'_>,
    shell: &Arc<Shell>,
) -> anyhow::Result<()> {
    // Rune's own flags, such as `--snap out.png`, separated by spaces.
    let rune_args = std::env::var("ICEBREAK_RUNE_ARGS")
        .map(|args| args.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default();
    let ran = icebreak_rune::run(
        runtime,
        root,
        icebreak_rune::Options {
            preview,
            rune_args,
            gpu: start.renderer.map(|renderer| renderer == "gpu"),
            desktop: shell.clone(),
            background: start.background,
            open_link: start.open_link.clone(),
            default_theme: start.default_theme,
            theme_dev: start.theme_dev.clone(),
            build: {
                let build = build_info::current();
                icebreak_rune::Build {
                    version: build.version().to_owned(),
                    headline: build.headline(),
                    channel: build.channel().label(),
                    details: build.details(),
                    tone: build.channel().tone(),
                    summary: build.summary(),
                }
            },
        },
    );
    // So the next start claims the folder at once, not once this process is gone.
    icebreak_rune::release_instance();
    let restart = start.restart_arguments();
    match ran? {
        icebreak_rune::Exit::Closed => Ok(()),
        icebreak_rune::Exit::Update => match shell.take_prepared() {
            Some(prepared) => finish_update(prepared, &restart),
            None => Ok(()),
        },
        icebreak_rune::Exit::Restart => relaunch(&restart),
    }
}
