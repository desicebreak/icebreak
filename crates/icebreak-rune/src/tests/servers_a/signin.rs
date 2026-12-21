//! The sign-in screen, drawn from each network's sign-in flow: its ways
//! in, and each phase its session reports.

use icebreak_app_state::SignInPhase;
use icebreak_model::network::Network;
use icebreak_protocol::{
    backend::SignInProgress,
    chat::{AccountEvent, Event},
};
use rune::Runtime;

use crate::{
    tests::{press, signed_out},
    window::Window,
};

use super::settle;

/// The sign-in screen showing Discord's way in.
fn on_discord() -> Runtime<Window> {
    let mut runtime = signed_out();
    if runtime.find("signin/network/discord").is_some() {
        press(&mut runtime, "signin/network/discord");
    }
    runtime
}

/// Discord's session reports `progress` on a sign-in under way.
fn progress(runtime: &mut Runtime<Window>, progress: SignInProgress) {
    let state = &mut runtime.state.client.app.state;
    if state.discord().sign_in.is_none() {
        state.discord_mut().sign_in = Some(SignInPhase::Starting);
    }
    runtime.state.client.apply(Event::Account(
        Network::Discord,
        AccountEvent::SignIn(progress),
    ));
    settle(runtime);
    settle(runtime);
}

#[test]
fn token_field_waits_for_use_a_token() {
    let mut runtime = on_discord();
    assert!(runtime.find("signin/use-token").is_some());
    assert!(runtime.find("signin/token").is_none());
    crate::tests::press(&mut runtime, "signin/use-token");
    settle(&mut runtime);
    assert!(runtime.find("signin/token").is_some());
    // Nothing pasted, nothing to send.
    assert!(runtime.find("signin/link").is_some());
}

#[test]
fn discords_way_in_shows_its_warning_and_both_buttons() {
    let runtime = on_discord();
    assert!(runtime.find("signin/code").is_some());
    assert!(runtime.find("signin/use-token").is_some());
    assert!(
        runtime.find("signin/login").is_none(),
        "Discord has no form"
    );
}

#[test]
fn the_code_panel_follows_the_sessions_progress() {
    let mut runtime = on_discord();
    progress(
        &mut runtime,
        SignInProgress::Code("https://discord.com/ra/test".into()),
    );
    assert!(runtime.find("signin/code").is_none(), "the code shows");
    assert!(runtime.state.qr.shown());
    progress(&mut runtime, SignInProgress::Scanned("alice".into()));
    assert!(!runtime.state.qr.shown(), "scanned, it goes");
    progress(
        &mut runtime,
        SignInProgress::Captcha("http://127.0.0.1:9/captcha".into()),
    );
    assert!(runtime.find("signin/captcha").is_some());
    progress(&mut runtime, SignInProgress::NoKeyring);
    assert!(runtime.find("signin/file").is_some());
    assert!(runtime.find("signin/keyring").is_some());
    progress(&mut runtime, SignInProgress::Failed("No.".into()));
    assert!(
        runtime.find("signin/code").is_some(),
        "it can be tried again"
    );
    progress(&mut runtime, SignInProgress::Done);
    assert_eq!(runtime.state.client.state().discord().sign_in, None);
}

/// Whether the tests list Matrix beside Discord (`ICEBREAK_TEST_NETWORKS`).
fn with_matrix() -> bool {
    icebreak_app_state::signs_in(Network::Matrix)
}

#[test]
fn one_network_needs_no_choice() {
    if with_matrix() {
        return;
    }
    let runtime = signed_out();
    assert!(runtime.find("signin/networks").is_none());
}

#[test]
fn the_chooser_switches_between_each_networks_way_in() {
    if !with_matrix() {
        return;
    }
    let mut runtime = signed_out();
    assert!(runtime.find("signin/network/matrix").is_some());
    // Matrix's form, its first field holding the flow's first value.
    assert!(runtime.find("signin/homeserver").is_some());
    assert!(runtime.find("signin/password").is_some());
    assert!(runtime.find("signin/login").is_some());
    assert_eq!(
        runtime
            .state
            .areas
            .servers
            .sign_in
            .text(Network::Matrix, "homeserver"),
        "https://example.org"
    );
    press(&mut runtime, "signin/network/discord");
    settle(&mut runtime);
    assert!(runtime.find("signin/homeserver").is_none());
    assert!(runtime.find("signin/code").is_some());
    press(&mut runtime, "signin/network/matrix");
    settle(&mut runtime);
    assert!(runtime.find("signin/homeserver").is_some());
}
