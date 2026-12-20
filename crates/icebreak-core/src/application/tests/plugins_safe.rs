use super::*;
use crate::plugins::state::Notice;
use icebreak_app_plugins::prelude::*;
use icebreak_app_plugins::*;
use icebreak_app_state::plugins::page::Request;
use icebreak_app_state::plugins::safe_mode::{self, Kept};
use icebreak_app_state::plugins::safe_mode::{Record, Why};
use icebreak_app_state::plugins::store::Package;
use icebreak_app_state::plugins::store::Store;
use icebreak_app_state::state::plugins::safe::CrashAnswer;
use icebreak_plugin_api::PluginId;
use icebreak_plugin_api::message::PluginStatus;
use std::collections::BTreeMap;
use std::path::Path;

/// Installs a plugin with a setting into `directory`'s store, on or off.
fn install(directory: &Path, id: &str, name: &str, enabled: bool) {
    let manifest = format!(
        "api = 1\nid = \"{id}\"\nname = \"{name}\"\nversion = \"0.1.0\"\n\
         entry = \"plugin.luau\"\n[limits]\nmemory_pages = 64\n\
         [permissions]\ncapabilities = []\nnetwork = []\n"
    );
    let module = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testing/plugins/bad_answer.luau"),
    )
    .expect("a module");
    let mut store = Store::open(directory).expect("a store");
    let plugin = PluginId::parse(id).expect("a plugin id");
    store
        .install(&Package {
            id: plugin.clone(),
            source: String::new(),
            path: String::new(),
            reference: String::new(),
            rev: "0".repeat(40),
            manifest,
            module,
            icon: None,
            assets: Vec::new(),
        })
        .expect("it installs");
    store.set_enabled(&plugin, enabled).expect("switched");
}

fn open(directory: &Path) -> Application {
    let mut app = new_application();
    let (events, _received) = tokio::sync::mpsc::unbounded_channel();
    app.open_plugins(directory, "0.3.0", events);
    app
}

fn on(app: &Application) -> Vec<String> {
    app.state
        .plugins
        .as_ref()
        .map(|plugins| plugins.on_named().into_keys().collect())
        .unwrap_or_default()
}

/// Leaves `record` in the store's sessions folder as a session that died
/// would: a record with no lock held.
fn died(directory: &Path, record: &Record) {
    let sessions = directory.join("plugins").join(safe_mode::SESSIONS);
    std::fs::create_dir_all(&sessions).expect("folder");
    std::fs::write(
        sessions.join("99-1.toml"),
        toml::to_string_pretty(record).expect("TOML"),
    )
    .expect("a record");
}

fn named(plugins: &[(&str, &str)]) -> BTreeMap<String, String> {
    plugins
        .iter()
        .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
        .collect()
}

#[test]
fn a_clean_start_asks_nothing_and_records_what_is_on() {
    let directory = tempfile::tempdir().expect("a data directory");
    install(directory.path(), "local.one", "One", true);
    let app = open(directory.path());
    assert_eq!(app.state.plugin_crash, None);
    let session = app
        .state
        .plugins
        .as_ref()
        .and_then(|plugins| plugins.session())
        .expect("a record");
    assert_eq!(session.record().on, named(&[("local.one", "One")]));
    assert!(session.path().exists(), "written while a plugin is on");
}

#[test]
fn a_crash_with_a_named_plugin_holds_the_plugins_off_until_answered() {
    let directory = tempfile::tempdir().expect("a data directory");
    install(directory.path(), "local.one", "One", true);
    install(directory.path(), "local.two", "Two", true);
    died(
        directory.path(),
        &Record {
            on: named(&[("local.one", "One"), ("local.two", "Two")]),
            changed: vec![safe_mode::Change {
                plugin: "local.two".into(),
                name: "Two".into(),
                how: safe_mode::How::TurnedOn,
                at: 1,
            }],
            ..Record::default()
        },
    );
    let app = open(directory.path());
    let crash = app.state.plugin_crash.clone().expect("asked");
    assert_eq!(crash.plugin.as_deref(), Some("local.two"));
    assert_eq!(crash.why, Some(Why::TurnedOn));
    assert_eq!(crash.paused.len(), 2, "both held off");
    assert!(on(&app).is_empty(), "nothing runs before the answer");

    // A second start before anyone answered asks again.
    drop(app);
    let mut app = open(directory.path());
    assert_eq!(
        app.state
            .plugin_crash
            .as_ref()
            .map(|crash| crash.paused.len()),
        Some(2),
        "the question outlives a restart"
    );

    app.plugins_crash_answer(CrashAnswer::TurnOff);
    assert_eq!(
        on(&app),
        vec!["local.one".to_owned()],
        "all but the named one"
    );
    assert_eq!(app.state.plugin_crash, None);
    assert_eq!(
        Store::open(directory.path()).expect("store").safe_mode(),
        Kept::default()
    );
    drop(app);
    let app = open(directory.path());
    assert_eq!(app.state.plugin_crash, None, "answered for good");
    assert_eq!(on(&app), vec!["local.one".to_owned()]);
}

#[test]
fn keep_them_starts_what_was_held_and_all_off_remembers_it() {
    let directory = tempfile::tempdir().expect("a data directory");
    install(directory.path(), "local.one", "One", true);
    let record = Record {
        on: named(&[("local.one", "One")]),
        hung: Some(safe_mode::Hang {
            plugin: "local.one".into(),
            name: "One".into(),
            seconds: 9,
        }),
        ..Record::default()
    };
    died(directory.path(), &record);
    let mut app = open(directory.path());
    assert!(on(&app).is_empty(), "held");
    app.plugins_crash_answer(CrashAnswer::Keep);
    assert_eq!(on(&app), vec!["local.one".to_owned()], "kept");

    drop(app);
    died(directory.path(), &record);
    let mut app = open(directory.path());
    app.plugins_crash_answer(CrashAnswer::AllOff);
    assert!(on(&app).is_empty(), "all off");
    assert_eq!(app.plugins_page().all_off, vec!["local.one".to_owned()]);
    app.plugins_page_request(Request::TurnBackOn);
    assert_eq!(on(&app), vec!["local.one".to_owned()], "and back");
}

#[test]
fn a_crash_with_no_evidence_starts_the_plugins_and_offers_them_all_off() {
    let directory = tempfile::tempdir().expect("a data directory");
    install(directory.path(), "local.one", "One", true);
    died(
        directory.path(),
        &Record {
            on: named(&[("local.one", "One")]),
            ..Record::default()
        },
    );
    let mut app = open(directory.path());
    let crash = app.state.plugin_crash.clone().expect("asked");
    assert_eq!(crash.plugin, None, "nobody named");
    assert!(crash.paused.is_empty(), "nothing held");
    assert_eq!(on(&app), vec!["local.one".to_owned()], "running");
    app.plugins_crash_answer(CrashAnswer::AllOff);
    assert!(on(&app).is_empty());
    assert_eq!(app.plugins_page().all_off, vec!["local.one".to_owned()]);
}

#[test]
fn a_crash_with_no_plugin_on_asks_nothing() {
    let directory = tempfile::tempdir().expect("a data directory");
    install(directory.path(), "local.one", "One", false);
    died(directory.path(), &Record::default());
    let app = open(directory.path());
    assert_eq!(app.state.plugin_crash, None);
    assert!(
        !directory
            .path()
            .join("plugins")
            .join(safe_mode::SESSIONS)
            .exists(),
        "the dead record is read once and goes"
    );
}

#[test]
fn all_off_and_back_on_restores_exactly_the_set_that_was_on() {
    let directory = tempfile::tempdir().expect("a data directory");
    install(directory.path(), "local.one", "One", true);
    install(directory.path(), "local.two", "Two", true);
    install(directory.path(), "local.three", "Three", false);
    let mut app = open(directory.path());
    app.plugins_page_request(Request::TurnAllOff);
    assert!(on(&app).is_empty(), "every plugin off");
    let remembered = vec!["local.one".to_owned(), "local.two".to_owned()];
    assert_eq!(app.plugins_page().all_off, remembered);
    assert_eq!(
        Store::open(directory.path())
            .expect("store")
            .safe_mode()
            .all_off
            .map(|all_off| all_off.plugins),
        Some(remembered.clone()),
        "kept in the lock file"
    );
    // Kept across a restart, whatever was turned on in between.
    drop(app);
    let mut app = open(directory.path());
    app.plugins_page_request(Request::SetEnabled {
        plugin: "local.three".into(),
        enabled: true,
    });
    app.plugins_page_request(Request::TurnBackOn);
    assert_eq!(on(&app), remembered, "exactly the set that was on");
    assert!(app.plugins_page().all_off.is_empty(), "and forgotten");
    let lock =
        std::fs::read_to_string(directory.path().join("plugins/lock.toml")).expect("the lock");
    assert!(!lock.contains("safe_mode"), "nothing left in the lock file");
}

#[test]
fn the_record_follows_what_this_run_turns_on() {
    let directory = tempfile::tempdir().expect("a data directory");
    install(directory.path(), "local.one", "One", false);
    let mut app = open(directory.path());
    let session = app
        .state
        .plugins
        .as_ref()
        .and_then(|plugins| plugins.session().cloned())
        .expect("a record");
    assert!(!session.path().exists(), "nothing on: nothing written");
    app.plugins_page_request(Request::SetEnabled {
        plugin: "local.one".into(),
        enabled: true,
    });
    let record = session.record();
    assert_eq!(record.on, named(&[("local.one", "One")]));
    assert_eq!(
        record.changed.last().map(|change| change.how),
        Some(safe_mode::How::TurnedOn)
    );
    assert!(session.path().exists());
    // The process dies here: what a start after it would say.
    let crash = record.blame().expect("asked");
    assert_eq!(crash.sentence(), "The last plugin you turned on was One.");
    // Closed on purpose: nothing is left for a later start.
    drop(session);
    drop(app);
    assert_eq!(safe_mode::previous(&directory.path().join("plugins")), None);
}

#[test]
fn a_fault_the_helper_reports_is_written_down() {
    let directory = tempfile::tempdir().expect("a data directory");
    install(directory.path(), "local.one", "One", true);
    let mut app = open(directory.path());
    let session = app
        .state
        .plugins
        .as_ref()
        .and_then(|plugins| plugins.session().cloned())
        .expect("a record");
    let plugin = PluginId::parse("local.one").expect("an id");
    // A fault the helper reports is evidence too.
    app.plugins_news_watched(News::Notice(Notice::Status {
        plugin,
        status: PluginStatus::Faulted {
            reason: "trapped".into(),
            memory_pages: 0,
        },
    }));
    assert_eq!(
        session
            .record()
            .faulted
            .first()
            .map(|fault| fault.name.as_str()),
        Some("One")
    );
    session.end();
}
