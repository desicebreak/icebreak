//! The sign-in screen, drawn from each network's sign-in flow: its ways
//! in, and each phase its session reports.

use icebreak_app_state::SignInPhase;
use icebreak_model::network::Network;
use icebreak_protocol::{
    backend::{Factor, SignInChallenge, SignInProgress},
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
fn discords_way_in_shows_its_form_and_both_buttons() {
    let runtime = on_discord();
    for key in [
        "signin/account",
        "signin/password",
        "signin/login",
        "signin/forgot",
        "signin/code",
        "signin/use-token",
    ] {
        assert!(runtime.find(key).is_some(), "{key}");
    }
}

/// What the window holds typed under `key`.
fn typed(runtime: &Runtime<Window>, key: &str) -> String {
    let fields = &runtime.state.areas.servers.sign_in;
    fields.text(Network::Discord, key).to_owned()
}

fn phase(runtime: &Runtime<Window>) -> Option<SignInPhase> {
    runtime.state.client.state().discord().sign_in.clone()
}

/// The sign-in screen with its form filled in and sent. A sign-in already
/// runs, so what's sent goes to it: the tests reach no network.
fn sent_a_password() -> Runtime<Window> {
    let mut runtime = on_discord();
    runtime.state.client.app.state.sign_in_backend = true;
    for (key, words) in [
        ("signin/account", "alice@example.com"),
        ("signin/password", "made-up-password"),
    ] {
        press(&mut runtime, key);
        runtime.paste(words);
        runtime.frame(1.0 / 60.0);
    }
    // A password's field to a screen reader, its words not in what it reads.
    let read = format!("{:?}", runtime.accessibility_json());
    assert!(read.contains("password-input"), "{read}");
    assert!(!read.contains("made-up-password"), "{read}");
    assert_eq!(typed(&runtime, "password"), "made-up-password");
    press(&mut runtime, "signin/login");
    settle(&mut runtime);
    runtime
}

#[test]
fn a_password_is_dropped_once_sent_and_its_sign_in_can_be_cancelled() {
    let mut runtime = sent_a_password();
    assert_eq!(phase(&runtime), Some(SignInPhase::Checking));
    assert_eq!(typed(&runtime, "password"), "");
    assert_eq!(typed(&runtime, "account"), "alice@example.com");
    press(&mut runtime, "signin/cancel");
    settle(&mut runtime);
    assert_eq!(phase(&runtime), None);
}

#[test]
fn the_challenge_panel_offers_the_other_ways_and_takes_a_code() {
    let mut runtime = sent_a_password();
    let asked = SignInChallenge {
        factor: Factor::Authenticator,
        others: vec![Factor::Backup, Factor::Sms(None)],
        passkey: true,
        error: Some("Wrong code.".into()),
    };
    progress(&mut runtime, SignInProgress::Challenge(asked));
    for key in [
        "signin/otp",
        "signin/verify",
        "signin/way/backup",
        "signin/way/sms",
        "signin/cancel",
    ] {
        assert!(runtime.find(key).is_some(), "{key}");
    }
    assert!(
        runtime.find("signin/resend").is_none(),
        "nothing was texted"
    );
    press(&mut runtime, "signin/otp");
    runtime.paste("123456");
    runtime.frame(1.0 / 60.0);
    press(&mut runtime, "signin/verify");
    settle(&mut runtime);
    assert_eq!(phase(&runtime), Some(SignInPhase::CheckingCode));
    assert!(runtime.find("signin/cancel").is_some());

    let texted = SignInChallenge {
        factor: Factor::Location("+1 ******0100".into()),
        others: Vec::new(),
        passkey: false,
        error: None,
    };
    progress(&mut runtime, SignInProgress::Challenge(texted));
    assert!(runtime.find("signin/resend").is_some());
}

#[test]
fn keeping_the_login_in_a_file_asks_for_the_password_again() {
    let mut runtime = sent_a_password();
    progress(&mut runtime, SignInProgress::NoKeyring);
    press(&mut runtime, "signin/file");
    settle(&mut runtime);
    assert_eq!(phase(&runtime), None);
    assert!(runtime.state.areas.servers.sign_in.in_file);
    assert!(runtime.find("signin/password").is_some());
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

/// A phone, which shows a captcha over its own window.
struct Phone(std::sync::Mutex<Vec<String>>);

impl icebreak_protocol::desktop::Desktop for Phone {
    fn shows_pages(&self) -> bool {
        true
    }

    fn show_page(&self, url: &str) -> bool {
        self.0.lock().unwrap().push(url.to_owned());
        true
    }
}

#[test]
fn a_phone_shows_the_captcha_itself() {
    let mut runtime = on_discord();
    let phone = std::sync::Arc::new(Phone(Default::default()));
    runtime.state.around = icebreak_rune_kit::ui::desktop::Around::for_tests(phone.clone());
    let page = "http://127.0.0.1:9/captcha/0123456789abcdef0123456789abcdef";
    progress(&mut runtime, SignInProgress::Captcha(page.into()));
    assert_eq!(*phone.0.lock().unwrap(), [page]);
    let says = |words: &str| {
        runtime
            .elements()
            .iter()
            .any(|element| element.text.as_deref() == Some(words))
    };
    assert!(says("Solve the captcha"));
    assert!(!says("Solve the captcha in your browser"));
    press(&mut runtime, "signin/captcha");
    settle(&mut runtime);
    assert_eq!(*phone.0.lock().unwrap(), [page, page], "open it again");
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
