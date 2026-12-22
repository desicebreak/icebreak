//! Tests of the start-up arguments `main` reads.

use super::*;

#[test]
fn a_restart_keeps_the_theme_flags_and_drops_the_one_start_ones() {
    let arguments = strings(&["--preview", "--data-dir", "folder"]);
    let start = Start {
        #[cfg(feature = "desktop")]
        console: true,
        renderer: Some("software"),
        background: true,
        default_theme: true,
        theme_dev: Some("my theme".into()),
        arguments: &arguments,
        open_link: Some("https://discord.com/channels/1/2".into()),
    };
    let restart = start.restart_arguments();
    assert_eq!(
        restart,
        [
            "--default-theme",
            "--theme-dev",
            "my theme",
            "--preview",
            "--data-dir",
            "folder"
        ]
    );
    // What the restart reads back is what this start had.
    let mut read = restart;
    assert!(flag_argument(&mut read, "--default-theme"));
    assert_eq!(
        theme_dev_argument(&mut read).unwrap(),
        Some("my theme".into())
    );
    assert_eq!(read, arguments);
}

#[test]
fn theme_dev_wants_a_folder_not_the_next_option() {
    let mut arguments = strings(&["--theme-dev", "--preview"]);
    assert!(theme_dev_argument(&mut arguments).is_err());
    let mut arguments = strings(&["--theme-dev"]);
    assert!(theme_dev_argument(&mut arguments).is_err());
}

fn strings(arguments: &[&str]) -> Vec<String> {
    arguments
        .iter()
        .map(|&argument| argument.to_owned())
        .collect()
}

#[test]
fn a_handed_link_is_never_read_as_an_option() {
    let mut arguments = strings(&["--data-dir", "folder", OPEN_LINK, "--preview"]);
    assert_eq!(handed_link(&mut arguments), Ok(Some("--preview".into())));
    assert_eq!(arguments, ["--data-dir", "folder"]);
    // `discord://-/channels/1/2" --data-dir "\\host\share`, put
    // into `"icebreak.exe" --open-link "%1"` as Windows does.
    let mut arguments = strings(&[
        OPEN_LINK,
        "discord://-/channels/1/2",
        "--data-dir",
        r"\\host\share",
    ]);
    assert_eq!(handed_link(&mut arguments), Err(3));
    assert!(arguments.is_empty());
    let mut arguments = strings(&["--background", OPEN_LINK]);
    assert_eq!(handed_link(&mut arguments), Ok(None));
    assert_eq!(arguments, ["--background"]);
}

#[test]
fn every_link_argument_is_taken_out() {
    let mut arguments = strings(&[
        "--data-dir",
        "folder",
        "discord://-/library",
        "ICEBREAK://channels/@me",
        "https://example.com/channels/10/11",
    ]);
    assert_eq!(
        link_arguments(&mut arguments),
        ["discord://-/library", "ICEBREAK://channels/@me"]
    );
    assert_eq!(
        arguments,
        ["--data-dir", "folder", "https://example.com/channels/10/11"]
    );
    let mut arguments = strings(&["session", "status"]);
    assert!(link_arguments(&mut arguments).is_empty());
    assert_eq!(arguments, ["session", "status"]);
}

#[cfg(feature = "desktop")]
#[test]
fn a_discord_web_link_is_taken_out_and_written_as_one_word() {
    let mut arguments = strings(&["https://discord.com/channels/10/11?a b"]);
    let links = link_arguments(&mut arguments);
    assert!(arguments.is_empty());
    assert_eq!(
        written_link(&links[0]).as_deref(),
        Some("https://discord.com/channels/10/11?a%20b")
    );
    assert_eq!(written_link("discord://-/settings/account"), None);
}

#[cfg(all(feature = "discord", feature = "fluxer", feature = "matrix"))]
#[test]
fn the_window_registers_all_three_networks_once() {
    let networks = networks();
    let mut ids = networks
        .iter()
        .map(|network| network.info().id)
        .collect::<Vec<_>>();
    ids.sort_unstable();
    assert_eq!(ids, ["discord", "fluxer", "matrix"]);
}
