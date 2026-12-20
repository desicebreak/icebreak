//! Hosts nobody has answered about, grants and their revocation, and the
//! wildcard.
use super::*;

#[test]
fn a_host_nobody_has_answered_about_is_pending_until_it_is() {
    let fixture = Fixture::open(
        policy(&[Capability::Network], &[], None),
        Table::fixed("api.example.com", &["93.184.216.34"]),
    );
    let url = "https://api.example.com/x";
    match fixture.fetch(url).expect("a dialog, not a refusal") {
        Outcome::AwaitingConsent { host, asking } => {
            assert_eq!(host, "api.example.com");
            assert_eq!(asking, Asking::Opened, "nothing was on screen about it");
        }
        Outcome::Done(_) => panic!("nothing may be sent before the person answers"),
    }
    assert!(fixture.recorder.plans().is_empty(), "nothing was held open");

    // A second request for the same host joins the dialog that is up, rather
    // than opening another.
    assert_eq!(
        fixture
            .grants
            .ask(&fixture.plugin, &host("api.example.com")),
        Ask::Joined
    );

    fixture
        .grants
        .answer(
            &fixture.plugin,
            &host("api.example.com"),
            true,
            Lasts::Stored,
        )
        .expect("an answer");
    let answer = fixture.done(url);
    assert_eq!(answer.response.status, 200);
    assert_eq!(fixture.recorder.plans().len(), 1);
}

/// Taking a host back stops an answer that is still arriving, not only the
/// next request.
#[test]
fn revoking_a_host_stops_an_answer_midway() {
    let recorder = Recorder::new(vec![Reply::ok(&[
        b"first".as_slice(),
        b"second".as_slice(),
        b"third".as_slice(),
    ])]);
    let fixture = Fixture::build(
        policy(&[Capability::Network], &[], None),
        Table::fixed("api.example.com", &["93.184.216.34"]),
        recorder,
    );
    let plugin = fixture.plugin.clone();
    let api = host("api.example.com");
    fixture
        .grants
        .answer(&plugin, &api, true, Lasts::Session)
        .expect("an answer");
    let grants = Arc::clone(&fixture.grants);
    let (taken, from) = (api, plugin);
    *fixture
        .recorder
        .midway
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(Box::new(move || {
        grants.revoke(&from, &taken).expect("a revocation");
    }));
    let error = fixture
        .fetch("https://api.example.com/x")
        .expect_err("the answer stops once the host is taken back");
    assert!(
        refusal(&error).contains("took api.example.com back"),
        "{}",
        refusal(&error)
    );
}

#[test]
fn a_grant_is_used_until_it_is_revoked_and_not_once_more() {
    let fixture = Fixture::open(
        policy(&[Capability::Network], &[], None),
        Table::fixed("api.example.com", &["93.184.216.34"]),
    );
    let plugin = fixture.plugin.clone();
    let api = host("api.example.com");
    fixture
        .grants
        .answer(&plugin, &api, true, Lasts::Session)
        .expect("an answer");
    assert!(fixture.fetch("https://api.example.com/x").is_ok());
    assert_eq!(fixture.recorder.plans().len(), 1);

    fixture.grants.revoke(&plugin, &api).expect("a revocation");
    let error = fixture
        .fetch("https://api.example.com/x")
        .expect_err("a revoked grant refuses the next request");
    assert!(
        refusal(&error).contains("api.example.com"),
        "{}",
        refusal(&error)
    );
    assert_eq!(
        fixture.recorder.plans().len(),
        1,
        "the request after the revocation never reached a socket"
    );
}

#[test]
fn a_bare_wildcard_is_refused_by_the_manifest() {
    assert!(HostPattern::parse("*").is_err());
    let manifest = r#"api = 1
id = "com.example.anywhere"
name = "Anywhere"
version = "1.0.0"
entry = "plugin.luau"

[permissions]
capabilities = ["network"]
network = ["*"]
"#;
    assert!(
        PluginManifest::parse(manifest).is_err(),
        "a plugin that may reach anywhere says nothing useful at install"
    );
}
