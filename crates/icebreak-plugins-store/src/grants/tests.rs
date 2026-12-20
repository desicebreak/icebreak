use super::*;

fn id(text: &str) -> PluginId {
    PluginId::parse(text).expect("a test id is valid")
}

fn host(text: &str) -> HostPattern {
    HostPattern::parse(text).expect("a test host is valid")
}

#[test]
fn an_answer_survives_a_restart_and_a_session_one_does_not() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("grants.toml");
    let plugin = id("com.example.weather");
    {
        let grants = Grants::load(&path).expect("a fresh file");
        grants
            .answer(&plugin, &host("api.example.com"), true, Lasts::Stored)
            .expect("stored");
        grants
            .answer(&plugin, &host("cdn.example.com"), true, Lasts::Session)
            .expect("session");
        assert_eq!(grants.ask(&plugin, &host("api.example.com")), Ask::Allowed);
    }
    let reopened = Grants::load(&path).expect("the file it wrote");
    let stored = host("api.example.com");
    let session = host("cdn.example.com");
    assert_eq!(reopened.ask(&plugin, &stored), Ask::Allowed);
    assert_eq!(
        reopened.ask(&plugin, &session),
        Ask::Asked,
        "a session answer is gone with the process"
    );
}

#[test]
fn removing_a_plugin_forgets_its_stored_answers() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("grants.toml");
    let plugin = id("com.example.weather");
    let grants = Grants::load(&path).expect("a fresh file");
    grants
        .answer(&plugin, &host("api.example.com"), true, Lasts::Stored)
        .expect("stored");
    grants.remove(&plugin).expect("removed");
    assert_eq!(grants.ask(&plugin, &host("api.example.com")), Ask::Asked);
    let reopened = Grants::load(&path).expect("the file it wrote");
    assert_eq!(
        reopened.ask(&plugin, &host("api.example.com")),
        Ask::Asked,
        "a plugin installed again under the id is asked again"
    );
}

#[test]
fn a_file_that_isnt_this_shape_starts_empty_and_keeps_its_contents() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("grants.toml");
    let nonsense = b"version = 99\n\n[plugins.\"com.example.weather\"]\n";
    std::fs::write(&path, nonsense).expect("a file to refuse");
    let grants = Grants::load(&path).expect("loading is forgiving");
    let plugin = id("com.example.weather");
    assert_eq!(grants.ask(&plugin, &host("api.example.com")), Ask::Asked);
    assert!(
        !path.exists(),
        "the refused file is not left to be read again"
    );
    let kept = path.with_extension("toml.invalid");
    assert_eq!(
        std::fs::read(&kept).expect("the refused file is kept"),
        nonsense,
        "the contents are kept for the person to look at"
    );
}

#[test]
fn only_one_dialog_per_plugin_and_the_same_host_joins_it() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let grants = Grants::load(directory.path().join("grants.toml")).expect("a fresh file");
    let plugin = id("com.example.weather");
    let first = host("api.example.com");
    let second = host("cdn.example.com");
    assert_eq!(grants.ask(&plugin, &first), Ask::Asked);
    assert_eq!(grants.ask(&plugin, &first), Ask::Joined);
    assert_eq!(grants.ask(&plugin, &second), Ask::Busy);
    grants
        .answer(&plugin, &first, true, Lasts::Session)
        .expect("an answer");
    assert_eq!(grants.ask(&plugin, &first), Ask::Allowed);
    assert_eq!(
        grants.ask(&plugin, &second),
        Ask::Asked,
        "once the dialog closes, the next host is asked about"
    );
}

#[test]
fn enough_refusals_silence_the_plugin_and_say_so() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let grants = Grants::load(directory.path().join("grants.toml")).expect("a fresh file");
    let plugin = id("com.example.weather");
    for round in 0..limits::MAX_DENIALS_BEFORE_SILENCE {
        let asked = host(&format!("host{round}.example.com"));
        assert_eq!(grants.ask(&plugin, &asked), Ask::Asked);
        grants
            .answer(&plugin, &asked, false, Lasts::Session)
            .expect("an answer");
    }
    let next = host("late.example.com");
    let Ask::Denied { reason } = grants.ask(&plugin, &next) else {
        panic!("a silenced plugin is refused without a dialog");
    };
    assert!(reason.contains("no longer asks"), "{reason}");
    assert!(grants.summary(&plugin).is_some());
    assert_eq!(
        grants.quiet_denials(&plugin),
        1,
        "the page counts the request nobody was asked about"
    );
    // The sentinel: a plugin that was never refused still gets its dialog.
    assert_eq!(grants.summary(&id("com.example.other")), None);
    assert_eq!(grants.quiet_denials(&id("com.example.other")), 0);
}

#[test]
fn a_revoked_grant_refuses_the_next_request_and_leaves_no_allow_behind() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("grants.toml");
    let grants = Grants::load(&path).expect("a fresh file");
    let plugin = id("com.example.weather");
    let api = host("api.example.com");
    grants
        .answer(&plugin, &api, true, Lasts::Stored)
        .expect("stored");
    assert_eq!(grants.ask(&plugin, &api), Ask::Allowed);
    grants.revoke(&plugin, &api).expect("a revocation");
    let Ask::Denied { reason } = grants.ask(&plugin, &api) else {
        panic!("a revoked grant refuses the next request");
    };
    assert!(reason.contains("api.example.com"), "{reason}");
    assert!(!grants.allowed(&plugin).contains(&api));
    let reopened = Grants::load(&path).expect("the file it wrote");
    assert_eq!(
        reopened.ask(&plugin, &api),
        Ask::Asked,
        "a revocation is not a stored refusal: a restart asks again"
    );
}

#[test]
fn a_stored_refusal_needs_no_second_dialog() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("grants.toml");
    let plugin = id("com.example.weather");
    let api = host("api.example.com");
    {
        let grants = Grants::load(&path).expect("a fresh file");
        grants
            .answer(&plugin, &api, false, Lasts::Stored)
            .expect("stored");
    }
    let reopened = Grants::load(&path).expect("the file it wrote");
    assert!(matches!(reopened.ask(&plugin, &api), Ask::Denied { .. }));
}
