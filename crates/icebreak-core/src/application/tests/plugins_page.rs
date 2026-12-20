use super::*;
use icebreak_app_plugins::page::PluginsPageHelpers;
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::plugins::installing;
use icebreak_app_state::plugins::marketplace::{self};
use icebreak_app_state::plugins::page::{
    self, BulkRow, BulkState, Catalog, Find, Helper, Progress, Request,
};
use icebreak_app_state::state::plugins::page::{Ask, BulkRun};

/// A JSON value tree as TOML text, as a plugin's manifest is written.
fn value_to_toml(value: &serde_json::Value) -> String {
    let value = toml::Value::try_from(value).expect("TOML values serialise");
    toml::to_string_pretty(&value).expect("TOML values serialise")
}

/// A run with no plugin system open still answers the page: nothing is
/// installed, and the only question left is whether plugins could run.
#[test]
fn the_page_without_a_runtime_has_no_plugins() {
    let app = new_application();
    let view = app.plugins_page();
    assert!(view.installed.is_empty(), "nothing is installed");
    // Whether the helper sits beside this test binary is the machine's
    // business; either answer is the truth while no runtime is open.
    assert!(matches!(view.helper, Helper::Stopped | Helper::Missing));
}

/// A picked `.luau` becomes a row: installed, not enabled, and drawn again
/// at once.
#[test]
fn a_picked_file_shows_up_installed_and_off() {
    let directory = tempfile::tempdir().expect("a data directory");
    let source = tempfile::tempdir().expect("a folder to pick from");
    let module = source.path().join("echo.luau");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testing/plugins/bad_answer.luau"),
        &module,
    )
    .expect("a module");
    // A plugin is its manifest: the module alone declares no command and
    // nothing to reach.
    std::fs::write(
        source.path().join("icebreak-plugin.toml"),
        "api = 1\nid = \"local.echo\"\nname = \"Echo\"\nversion = \"0.1.0\"\n\
         entry = \"echo.luau\"\n[limits]\nmemory_pages = 64\n\
         [permissions]\ncapabilities = []\nnetwork = []\n",
    )
    .expect("its manifest");

    let mut app = new_application();
    let (events, _received) = tokio::sync::mpsc::unbounded_channel();
    app.open_plugins(directory.path(), "0.3.0", events);

    let effects = app.plugins_page_request(Request::InstallFile(module));
    assert_eq!(effects.len(), 1, "the page draws itself again");

    let view = app.plugins_page();
    assert_eq!(view.installed.len(), 1, "it is listed");
    assert_eq!(view.installed[0].id, "local.echo");
    assert!(!view.installed[0].enabled, "and off until the person says");
    assert_eq!(
        view.installed[0].status,
        icebreak_app_state::plugins::page::Status::Off
    );
}

/// The page's requests that the runtime can't do yet answer nothing rather
/// than failing, so a page with a marketplace tab and no marketplace still
/// works.
///
/// Finding a plugin is answered without a runtime too: the page says why
/// rather than staying on a spinner, which is one redraw and no fetch.
#[test]
fn finding_a_plugin_without_a_runtime_says_why() {
    let mut app = new_application();
    let effects = app.plugins_page_request(Request::Find {
        url: "https://example.org/ada/word-filter".into(),
    });
    assert_eq!(effects.len(), 1, "one redraw");
    assert!(matches!(app.plugin_page.find, Find::Failed { .. }));
}

/// A setting changed on the page is checked, kept and shown: the runtime
/// reads the schema its manifest declares, refuses what it can't take in
/// plain words, and writes down what it can, with nothing running and no
/// restart.
#[test]
fn a_setting_changed_on_the_page_is_checked_and_stored() {
    use icebreak_app_state::plugins::settings::{Edit, Input, Value as SettingValue};

    let (mut app, _held) = with_settings_plugin();

    let effects = app.plugins_page_request(Request::Setting {
        plugin: "local.settings".into(),
        edit: Edit::Set {
            key: "mode".into(),
            value: Input::Text("hide".into()),
        },
    });
    assert_eq!(effects.len(), 1, "the page draws itself again");

    // A value the form can't take changes nothing, and says why under its
    // field: the refusal is the runtime's, because the page's own copy of
    // the form is read back from the store.
    app.plugins_page_request(Request::Setting {
        plugin: "local.settings".into(),
        edit: Edit::Set {
            key: "shortest".into(),
            value: Input::Text("banana".into()),
        },
    });
    let view = app.plugins_page();
    let form = &view.installed[0].settings;
    assert!(
        form.refused.contains_key("shortest"),
        "a refused value keeps its reason: {:?}",
        form.refused
    );
    assert_eq!(
        form.values.get("shortest"),
        Some(&SettingValue::Integer(3)),
        "and the value it had"
    );

    // What was taken is written down. The store writes on a thread of its
    // own, once 500 ms pass without another change.
    std::thread::sleep(std::time::Duration::from_millis(700));
    let view = app.plugins_page();
    assert_eq!(
        view.installed[0].settings.values.get("mode"),
        Some(&SettingValue::Text("hide".into())),
        "the page reads back what it stored"
    );
    assert!(
        view.installed[0].settings.refused.contains_key("shortest"),
        "a refusal stays until that field changes, not until any does"
    );

    // A value the field does take clears it.
    app.plugins_page_request(Request::Setting {
        plugin: "local.settings".into(),
        edit: Edit::Set {
            key: "shortest".into(),
            value: Input::Text("5".into()),
        },
    });
    let view = app.plugins_page();
    assert!(
        view.installed[0].settings.refused.is_empty(),
        "a field that changed forgets its refusal: {:?}",
        view.installed[0].settings.refused
    );
    let mut stored = None;
    for _ in 0..20 {
        stored = app.plugins_page().installed[0]
            .settings
            .values
            .get("shortest")
            .cloned();
        if stored == Some(SettingValue::Integer(5)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(
        stored,
        Some(SettingValue::Integer(5)),
        "and the value it took is written down"
    );
}

/// A plugin whose manifest declares two settings, installed but off: the
/// form is the manifest's, so it exists without anything running.
fn settings_plugin() -> installing::Fetched {
    let manifest = "\
api = 1
id = \"local.settings\"
name = \"Settings\"
version = \"0.1.0\"
entry = \"plugin.luau\"

[limits]
memory_pages = 64

[permissions]
capabilities = []
network = []

[[settings]]
key = \"mode\"
type = \"select\"
label = \"When a word matches\"
default = \"replace\"
options = [\"hide\", \"replace\"]

[[settings]]
key = \"shortest\"
type = \"integer\"
label = \"Shortest word\"
min = 1
max = 20
default = 3
";
    let mut fetched = fetched_plugin("local.settings", "Settings", &[]);
    fetched.manifest = manifest.to_owned();
    fetched.source = "https://codeberg.org/ada/sample".into();
    fetched.reference.clear();
    fetched.path.clear();
    fetched
}

fn with_settings_plugin() -> (
    Application,
    (
        tempfile::TempDir,
        tokio::sync::mpsc::UnboundedReceiver<icebreak_app_state::chat::Event>,
    ),
) {
    let fetched = settings_plugin();
    let (mut app, held) = marketplace_with(&[(&fetched, "Settings", &[])]);
    app.state
        .plugins
        .as_mut()
        .unwrap()
        .install(&fetched.into_package())
        .unwrap();
    (app, held)
}

fn bring_item(id: &str, settings: serde_json::Value) -> page::BringItem {
    page::BringItem {
        id: id.into(),
        name: "Settings".into(),
        theirs: "TheirSettings".into(),
        settings: settings
            .as_object()
            .expect("an object")
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
        unknown: vec!["leftOver".into()],
    }
}

fn brought(app: &Application) -> Vec<page::Brought> {
    match &app.plugins_page().bring.run {
        page::BringRun::Done(done) => done.to_vec(),
        other => panic!("still {other:?}"),
    }
}

/// A plugin brought over that is installed already is turned on and set
/// up: each value checked by its setting, a number past the range at its
/// nearest end, and what can't be used said with why.
#[test]
fn bringing_an_installed_plugin_turns_it_on_with_their_settings() {
    let (mut app, _held) = with_settings_plugin();

    app.plugins_page_request(Request::Bring {
        items: vec![bring_item(
            "local.settings",
            serde_json::json!({"mode": "hide", "shortest": 99, "nope": true, "mode2": 1}),
        )],
        powerful: false,
    });
    let done = brought(&app);
    assert_eq!(done.len(), 1);
    let one = &done[0];
    assert_eq!(one.result, Ok(()));
    assert!(one.already, "it was installed");
    assert_eq!(one.applied, ["mode", "shortest"]);
    let refused: Vec<&str> = one.refused.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(refused, ["mode2", "nope"]);
    assert_eq!(one.unknown, ["leftOver"]);
    // The store writes on a thread of its own, once 500 ms pass without
    // another change, and the page reads back what it stored.
    let mut stored = None;
    for _ in 0..30 {
        let view = app.plugins_page();
        let plugin = view.plugin("local.settings").expect("installed");
        assert!(plugin.enabled, "turned on");
        stored = Some((
            plugin.settings.values.get("shortest").cloned(),
            plugin.settings.values.get("mode").cloned(),
        ));
        if stored.as_ref().is_some_and(|(shortest, _)| {
            *shortest == Some(icebreak_app_state::plugins::settings::Value::Integer(20))
        }) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(
        stored,
        Some((
            Some(icebreak_app_state::plugins::settings::Value::Integer(20)),
            Some(icebreak_app_state::plugins::settings::Value::Text(
                "hide".into()
            ))
        )),
        "99 is past 20: it comes over as 20"
    );
}

/// A plugin the marketplace doesn't list (or with no marketplace read)
/// isn't fetched from anywhere else: the summary says so, and the rest
/// carry on.
#[test]
fn bringing_a_plugin_the_marketplace_doesnt_list_says_why() {
    let (mut app, _held) = with_settings_plugin();
    app.plugins_page_request(Request::Bring {
        items: vec![
            bring_item("io.example.missing", serde_json::json!({})),
            bring_item("local.settings", serde_json::json!({})),
        ],
        powerful: false,
    });
    let done = brought(&app);
    assert_eq!(done.len(), 2);
    assert!(
        done[0]
            .result
            .as_ref()
            .unwrap_err()
            .contains("doesn't list")
    );
    assert_eq!(done[1].result, Ok(()));
}

#[test]
fn importing_skips_an_installed_copy_outside_the_review() {
    let id = "local.settings";
    for case in [
        "fork",
        "branch",
        "path",
        "revision",
        "module",
        "permissions",
        "powerful",
        "closed",
    ] {
        let mut fetched = settings_plugin();
        let listed: &[&str] = if case == "powerful" {
            &["fs.full"]
        } else {
            &[]
        };
        let (mut app, _held) = marketplace_with(&[(&fetched, "Settings", listed)]);
        match case {
            "fork" => fetched.source = "https://codeberg.org/other/sample".into(),
            "branch" => fetched.reference = "test".into(),
            "path" => fetched.path = "other".into(),
            "revision" => fetched.rev = "b".repeat(40),
            "module" => {
                fetched.module =
                    Some(include_bytes!("../../../../../testing/plugins/echo.luau").to_vec());
            }
            "permissions" | "powerful" => {
                fetched.manifest = fetched
                    .manifest
                    .replace("capabilities = []", r#"capabilities = ["fs.full"]"#);
            }
            "closed" => app.plugin_page.registry = None,
            _ => unreachable!(),
        }
        app.state
            .plugins
            .as_mut()
            .unwrap()
            .install(&fetched.into_package())
            .unwrap();
        let before = app
            .plugins_page()
            .plugin(id)
            .unwrap()
            .settings
            .values
            .clone();
        app.plugins_page_request(Request::Bring {
            items: vec![bring_item(id, serde_json::json!({"mode": "hide"}))],
            powerful: case != "powerful",
        });
        assert!(brought(&app)[0].result.is_err(), "{case}");
        let page = app.plugins_page();
        let installed = page.plugin(id).unwrap();
        assert!(!installed.enabled, "{case}");
        assert_eq!(installed.settings.values, before, "{case}");
    }
}

#[test]
fn an_import_can_only_install_what_the_person_reviewed() {
    let id = "org.example.import";
    for case in [
        "matching",
        "wrong_id",
        "closed",
        "replaced",
        "revision",
        "module",
        "capability",
        "host",
        "blocking",
    ] {
        let declared = if case == "blocking" {
            "messages.intercept"
        } else {
            "network"
        };
        let mut fetched = fetched_plugin(id, "Import", &[declared]);
        let (mut app, _held) = marketplace_with(&[(&fetched, "Import", &[declared])]);
        app.plugin_page.bring.reviewed = app.plugin_page.reviewed_catalog();
        app.plugin_page.bring.powerful = true;
        app.plugin_page.bring.total = 1;
        app.plugin_page.bring.current = Some(bring_item(id, serde_json::json!({})));
        let url = asked(&mut app, &fetched, Ask::Bring { id: id.into() });
        match case {
            "closed" => {
                app.plugins_page_request(Request::Close);
            }
            "replaced" => {
                let (other, _held) = marketplace_with(&[(&fetched, "Import", &[declared])]);
                app.plugin_page.registry = other.plugin_page.registry;
            }
            "wrong_id" => fetched = fetched_plugin("org.example.other", "Other", &[declared]),
            "revision" => fetched.rev = "b".repeat(40),
            "module" => fetched.module.as_mut().unwrap().push(0),
            "capability" => fetched = fetched_plugin(id, "Import", &["storage"]),
            "host" => {
                fetched.manifest = fetched
                    .manifest
                    .replace("network = []", r#"network = ["example.org"]"#);
                assert_eq!(fetched.review().network, ["example.org"]);
            }
            "blocking" => {
                fetched.manifest = format!("on_failure = \"block\"\n{}", fetched.manifest);
                assert!(fetched.review().blocks);
            }
            _ => {}
        }
        app.plugins_fetched(url, Ok(fetched));
        let done = brought(&app);
        assert_eq!(done.len(), 1);
        let accepted = case == "matching";
        assert_eq!(
            done[0].result.is_ok(),
            accepted,
            "{case}: {:?}",
            done[0].result
        );
        assert_eq!(
            app.plugins_page().plugin(id).map(|p| p.enabled),
            accepted.then_some(true),
            "{case}"
        );
        app.plugins_page_request(Request::ForgetClients);
        assert!(matches!(app.plugins_page().bring.run, page::BringRun::Idle));
    }
}

/// Nothing is read from another client unless asked: a page opened and
/// closed has looked nowhere.
#[test]
fn the_page_looks_for_no_client_on_its_own() {
    let mut app = new_application();
    app.plugins_page_request(Request::Open);
    assert!(app.plugins_page().bring.found.is_none());
    app.plugins_page_request(Request::ReadClientFolder(
        "/nonexistent/icebreak-test".into(),
    ));
    assert!(app.plugins_page().bring.problem.is_some());
    app.plugins_page_request(Request::Close);
    assert!(
        app.plugins_page().bring.problem.is_none(),
        "closing forgets it"
    );
}

#[test]
fn requests_the_runtime_cannot_do_answer_nothing() {
    let mut app = new_application();
    for request in [
        Request::Close,
        Request::Confirm,
        Request::SetEnabled {
            plugin: "not a plugin id".into(),
            enabled: true,
        },
    ] {
        assert!(
            app.plugins_page_request(request).is_empty(),
            "nothing to do without a runtime"
        );
    }
}

/// The Advanced pickers apply at once: each changes its own number, keeps
/// the other as it was, and redraws the page once with the pair in force.
#[test]
fn the_advanced_limits_apply_at_once_and_only_their_own_number() {
    let directory = tempfile::tempdir().expect("a data directory");
    let mut app = new_application();
    let (events, _received) = tokio::sync::mpsc::unbounded_channel();
    app.open_plugins(directory.path(), "0.0.0", events);

    let effects = app.plugins_page_request(Request::SetMemoryBudget(512));
    assert_eq!(effects.len(), 1, "one redraw");
    let view = app.plugins_page();
    assert_eq!(view.advanced.memory_budget, 512);
    assert_eq!(
        view.advanced.idle_minutes, 5,
        "the idle time is untouched by the budget"
    );

    let effects = app.plugins_page_request(Request::SetIdleMinutes(15));
    assert_eq!(effects.len(), 1, "one redraw");
    let view = app.plugins_page();
    assert_eq!(
        view.advanced.memory_budget, 512,
        "the budget is untouched by the idle time"
    );
    assert_eq!(view.advanced.idle_minutes, 15);
}

/// Without a plugin runtime the pickers move and change nothing: the page
/// keeps showing the pair the helper would run with.
#[test]
fn the_advanced_limits_without_a_runtime_stay_the_defaults() {
    let mut app = new_application();
    for request in [Request::SetMemoryBudget(512), Request::SetIdleMinutes(15)] {
        assert!(
            app.plugins_page_request(request).is_empty(),
            "nothing to do without a runtime"
        );
    }
    let view = app.plugins_page();
    assert_eq!(view.advanced.memory_budget, 2048);
    assert_eq!(view.advanced.idle_minutes, 5);
}

/// The page opening without a runtime says why the marketplace is empty
/// rather than staying on a spinner; closing it drops what was there.
#[test]
fn the_marketplace_without_a_runtime_says_why_it_is_empty() {
    let mut app = new_application();
    assert_eq!(
        app.plugins_page_request(Request::Open).len(),
        1,
        "one redraw"
    );
    assert!(matches!(app.plugin_page.catalog, Catalog::Failed(_)));
    // Nothing to browse, so the tab's state goes back to Unloaded, which
    // is one redraw and nothing held.
    assert_eq!(app.plugins_page_request(Request::Close).len(), 1);
    assert!(matches!(app.plugins_page().catalog, Catalog::Unloaded));
    // An install from a listing nobody read says so rather than hanging.
    assert!(
        app.plugins_page_request(Request::Install {
            plugin: "com.example.word-filter".into()
        })
        .is_empty()
    );
    assert!(
        app.state.notice.is_some(),
        "it says the marketplace doesn't list it"
    );
}

/// The marketplace's catalog, and the icons it holds, exist only while the
/// page is open: closing it drops the whole catalog, and nothing keeps a
/// copy.
#[test]
fn closing_the_page_drops_the_catalog_and_its_icons() {
    let mut app = new_application();
    let catalog = registry(Some(webp_fixture()));
    assert_eq!(catalog.icon_count(), 1, "its icon's bytes are held");
    app.plugin_page.catalog = Catalog::Ready(std::sync::Arc::clone(&catalog.listings));
    app.plugin_page.registry = Some(std::sync::Arc::new(catalog));
    app.plugin_page.asked = true;
    app.plugin_page.open = true;
    assert!(matches!(app.plugins_page().catalog, Catalog::Ready(_)));

    let effects = app.plugins_page_request(Request::Close);
    assert_eq!(effects.len(), 1, "the page draws itself again");
    assert!(
        app.plugin_page.registry.is_none(),
        "the entries and the icons' bytes are gone"
    );
    assert!(matches!(app.plugins_page().catalog, Catalog::Unloaded));
}

/// A registry read that arrives after the page closed is dropped rather
/// than held: the page is what keeps a marketplace in memory, and a fetch
/// in flight when it closes is no exception.
#[test]
fn a_catalog_that_arrives_after_the_page_closed_is_dropped() {
    let mut app = new_application();
    app.plugins_page_request(Request::Open);
    app.plugins_page_request(Request::Close);
    app.plugins_catalog_read(
        marketplace::REGISTRY.into(),
        Ok(Box::new(registry(Some(webp_fixture())))),
    );
    assert!(app.plugin_page.registry.is_none(), "nothing is kept");
    assert!(matches!(app.plugins_page().catalog, Catalog::Unloaded));
}

/// A plugin in a folder, as a fetch would hand it over, pinned to a commit
/// the registry below names.
fn fetched_plugin(id: &str, name: &str, capabilities: &[&str]) -> installing::Fetched {
    let source = tempfile::tempdir().expect("a folder");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../testing/plugins/bad_answer.luau"),
        source.path().join("plugin.luau"),
    )
    .expect("a module");
    let capabilities = serde_json::json!(capabilities);
    std::fs::write(
        source.path().join("icebreak-plugin.toml"),
        value_to_toml(&serde_json::json!({
            "api": 1, "id": id, "name": name, "version": "1.0.0",
            "entry": "plugin.luau", "limits": { "memory_pages": 64 },
            "permissions": { "capabilities": capabilities, "network": [] }
        })),
    )
    .expect("its manifest");
    let mut fetched = installing::from_folder(source.path()).expect("a plugin");
    fetched.rev = "a".repeat(40);
    fetched
}

/// A registry listing `plugins` as they were fetched, each asking for
/// `listed` capabilities, open on a page with a runtime.
fn marketplace_with(
    plugins: &[(&installing::Fetched, &str, &[&str])],
) -> (
    Application,
    (
        tempfile::TempDir,
        tokio::sync::mpsc::UnboundedReceiver<icebreak_app_state::chat::Event>,
    ),
) {
    let directory = tempfile::tempdir().expect("a data directory");
    let mut app = new_application();
    let (events, received) = tokio::sync::mpsc::unbounded_channel();
    // Nothing here reads what the runtime announces: the fetches the page
    // asks for are answered by the test itself, and the channel is kept
    // open for as long as the test holds the second part.
    app.open_plugins(directory.path(), "0.0.0", events);
    let mut entries = Vec::new();
    let mut ids = Vec::new();
    for (fetched, name, listed) in plugins {
        let id = fetched.id.to_string();
        let written = value_to_toml(&serde_json::json!({
            "api": 1, "id": id, "name": name, "version": "1.0.0",
            "repo": "https://codeberg.org/ada/sample", "path": "",
            "rev": fetched.rev,
            "sha256": icebreak_app_state::plugins::store::sha256(fetched.module.as_deref().unwrap_or_default()),
            "source": "https://codeberg.org/ada/sample", "license": "MIT",
            "permissions": { "capabilities": listed, "network": [] }
        }));
        entries.push((format!("plugins/{id}.toml"), written));
        ids.push(id);
    }
    let catalog = icebreak_app_state::plugins::marketplace::Catalog::read(
        marketplace::REGISTRY,
        &"a".repeat(40),
        &value_to_toml(&serde_json::json!({ "api": 1, "plugins": ids, "delisted": [] })),
        &entries,
        &[],
    )
    .expect("a registry");
    app.plugin_page.catalog = Catalog::Ready(std::sync::Arc::clone(&catalog.listings));
    app.plugin_page.registry = Some(std::sync::Arc::new(catalog));
    app.plugin_page.open = true;
    (app, (directory, received))
}

/// Asks as the marketplace row does, without the fetch: the answer is the
/// test's.
fn asked(app: &mut Application, fetched: &installing::Fetched, ask: Ask) -> String {
    let url = format!(
        "https://codeberg.org/ada/sample@{}#{}",
        fetched.rev, fetched.id
    );
    app.plugin_page
        .progress
        .insert(ask.id().to_owned(), Progress::Fetching);
    app.plugin_page.asks.insert(url.clone(), ask);
    url
}

/// An install from the marketplace answers on its row: it is fetching, then
/// its review is open, then it says Installing the moment it is confirmed
/// (nothing is written until `Write`), then installed; the page's tab and
/// its find state beside it are not the install's to move.
#[test]
fn an_install_says_where_it_is_on_its_row() {
    let fetched = fetched_plugin("org.example.alpha", "Alpha", &["storage"]);
    let (mut app, _directory) = marketplace_with(&[(&fetched, "Alpha", &["storage"])]);
    let url = asked(
        &mut app,
        &fetched,
        Ask::Install {
            id: "org.example.alpha".into(),
        },
    );
    assert_eq!(
        app.plugins_page().progress.get("org.example.alpha"),
        Some(&Progress::Fetching)
    );
    assert!(
        matches!(app.plugins_page().find, Find::Idle),
        "reading it shows nothing over the page"
    );

    app.plugins_fetched(url, Ok(fetched));
    assert!(matches!(app.plugins_page().find, Find::Review(_)));
    assert_eq!(
        app.plugins_page().progress.get("org.example.alpha"),
        Some(&Progress::Waiting)
    );

    let effects = app.plugins_page_request(Request::Confirm);
    assert!(!effects.is_empty(), "the page draws again at once");
    assert_eq!(
        app.plugins_page().progress.get("org.example.alpha"),
        Some(&Progress::Installing),
        "its row says it is installing"
    );
    assert!(
        app.plugins_page().installed.is_empty(),
        "and nothing is written before the page has said so"
    );

    app.plugins_page_request(Request::Write);
    let view = app.plugins_page();
    assert_eq!(view.installed.len(), 1);
    assert!(!view.installed[0].enabled, "it goes in off");
    assert_eq!(
        view.progress.get("org.example.alpha"),
        Some(&Progress::Installed)
    );
    assert!(matches!(view.find, Find::Idle));
}

/// Several installs are asked for while browsing: their reviews wait their
/// turn, one open at a time, and cancelling one opens the next.
#[test]
fn reviews_asked_together_open_one_after_another() {
    let first = fetched_plugin("org.example.alpha", "Alpha", &["storage"]);
    let second = fetched_plugin("org.example.beta", "Beta", &["storage"]);
    let (mut app, _directory) = marketplace_with(&[
        (&first, "Alpha", &["storage"]),
        (&second, "Beta", &["storage"]),
    ]);
    let one = asked(
        &mut app,
        &first,
        Ask::Install {
            id: "org.example.alpha".into(),
        },
    );
    let two = asked(
        &mut app,
        &second,
        Ask::Install {
            id: "org.example.beta".into(),
        },
    );
    app.plugins_fetched(two, Ok(second));
    app.plugins_fetched(one, Ok(first));
    let Find::Review(open) = app.plugins_page().find else {
        panic!("a review is open");
    };
    assert_eq!(open.id, "org.example.beta", "the first to arrive is first");
    assert_eq!(app.plugin_page.ready.len(), 1, "the other waits");

    app.plugins_page_request(Request::Cancel);
    let view = app.plugins_page();
    let Find::Review(open) = &view.find else {
        panic!("the next review opens");
    };
    assert_eq!(open.id, "org.example.alpha");
    assert!(
        !view.progress.contains_key("org.example.beta"),
        "a cancelled one is no longer on its way"
    );
}

/// A run of installs from a selection: each one is checked against its
/// listing and goes in with no review of its own, one that asks for more
/// than its listing says is refused with the reason, and the summary
/// counts them.
#[test]
fn a_selections_installs_are_checked_and_counted() {
    let honest = fetched_plugin("org.example.alpha", "Alpha", &["storage"]);
    let greedy = fetched_plugin("org.example.beta", "Beta", &["storage", "messages.read"]);
    let (mut app, _directory) = marketplace_with(&[
        (&honest, "Alpha", &["storage"]),
        (&greedy, "Beta", &["storage"]),
    ]);
    app.plugin_page.bulk = Some(BulkRun {
        reviewed: app.plugin_page.reviewed_catalog(),
        rows: ["org.example.alpha", "org.example.beta"]
            .map(|id| BulkRow {
                id: id.into(),
                name: id.into(),
                state: BulkState::Fetching,
            })
            .to_vec(),
        queue: std::collections::VecDeque::new(),
        turn_on: false,
    });
    let one = asked(
        &mut app,
        &honest,
        Ask::Bulk {
            id: "org.example.alpha".into(),
        },
    );
    app.plugins_fetched(one, Ok(honest));
    assert!(
        matches!(app.plugins_page().find, Find::Idle),
        "no review of its own"
    );
    assert_eq!(app.plugins_page().installed.len(), 1);

    let two = asked(
        &mut app,
        &greedy,
        Ask::Bulk {
            id: "org.example.beta".into(),
        },
    );
    app.plugins_fetched(two, Ok(greedy));
    let bulk = app.plugins_page().bulk.expect("a summary");
    assert!(bulk.finished());
    assert_eq!(bulk.counts(), (1, 0, 1));
    let BulkState::Failed(why) = &bulk.rows[1].state else {
        panic!("the greedy one failed");
    };
    assert!(why.contains("asks for more"), "{why}");
    assert_eq!(app.plugins_page().installed.len(), 1, "it wasn't installed");

    // The summary is dismissed once, when it is over.
    app.plugins_page_request(Request::EndBulk);
    assert!(app.plugins_page().bulk.is_none());
}

/// Plugins that are installed already are passed over and say so, and one
/// the marketplace doesn't list fails with that reason, with nothing
/// fetched for either; stopping leaves the rest unstarted.
#[test]
fn a_selection_skips_what_is_installed_and_can_be_stopped() {
    let fetched = fetched_plugin("org.example.alpha", "Alpha", &["storage"]);
    let (mut app, _directory) = marketplace_with(&[(&fetched, "Alpha", &["storage"])]);
    let url = asked(
        &mut app,
        &fetched,
        Ask::Install {
            id: "org.example.alpha".into(),
        },
    );
    app.plugins_fetched(url, Ok(fetched));
    app.plugins_page_request(Request::Confirm);
    app.plugins_page_request(Request::Write);
    assert_eq!(app.plugins_page().installed.len(), 1);

    app.plugins_page_request(Request::InstallMany {
        plugins: vec!["org.example.alpha".into(), "org.example.gone".into()],
        turn_on: true,
    });
    let bulk = app.plugins_page().bulk.expect("a summary");
    assert_eq!(bulk.counts(), (0, 1, 1));
    assert_eq!(
        bulk.rows[0].state,
        BulkState::Skipped("already installed".into())
    );
    assert!(bulk.finished(), "nothing was left to fetch");
}

/// Advanced's switch: a plugin that asks for nothing risky goes in on the
/// click and says so, one that reads messages is still reviewed, and with
/// the switch off both are.
#[test]
fn skipping_the_review_is_only_for_what_asks_for_nothing_risky() {
    for (skip, capabilities, reviewed) in [
        (true, &["storage"][..], false),
        (true, &["storage", "messages.read"][..], true),
        (false, &["storage"][..], true),
    ] {
        let fetched = fetched_plugin("org.example.alpha", "Alpha", capabilities);
        let (mut app, _directory) = marketplace_with(&[(&fetched, "Alpha", capabilities)]);
        app.plugins_page_request(Request::SkipReview(skip));
        let url = asked(
            &mut app,
            &fetched,
            Ask::Install {
                id: "org.example.alpha".into(),
            },
        );
        app.plugins_fetched(url, Ok(fetched));
        let view = app.plugins_page();
        assert_eq!(
            matches!(view.find, Find::Review(_)),
            reviewed,
            "skip {skip}, {capabilities:?}"
        );
        assert_eq!(view.installed.len(), usize::from(!reviewed));
    }
}

/// A plugin installed from a URL of its own, whose id the marketplace
/// also lists from another repository, is updated from its own source:
/// what that fetch gives is installed, not refused because its commit
/// isn't the entry's pin. Nor does it need the marketplace open, as a
/// URL install nobody lists doesn't.
#[test]
fn a_url_install_listed_elsewhere_updates_from_its_own_source() {
    let id = "org.example.alpha";
    let listed = fetched_plugin(id, "Alpha", &["storage"]);
    let (mut app, _directory) = marketplace_with(&[(&listed, "Alpha", &["storage"])]);
    let own = |rev: char| {
        let mut fetched = fetched_plugin(id, "Alpha", &["storage"]);
        fetched.source = "file:///home/ada/ports".into();
        fetched.path = "plugins/alpha".into();
        fetched.reference = "stable".into();
        fetched.rev = rev.to_string().repeat(40);
        fetched
    };
    app.state
        .plugins
        .as_mut()
        .expect("a runtime")
        .install(&own('b').into_package())
        .expect("it installs from its URL");

    for (rev, registry) in [('c', true), ('d', false)] {
        if !registry {
            app.plugin_page.registry = None;
        }
        app.plugins_page_request(Request::Update { plugin: id.into() });
        let url = app
            .plugin_page
            .asks
            .keys()
            .next()
            .cloned()
            .expect("an update on its way");
        assert_eq!(
            url, "file:///home/ada/ports#ref=stable&path=plugins/alpha",
            "it fetches its own source, not the entry's pin"
        );
        app.plugins_fetched(url, Ok(own(rev)));
        let view = app.plugins_page();
        assert_eq!(
            view.progress.get(id),
            Some(&Progress::Installed),
            "registry read: {registry}"
        );
        let installed = view.plugin(id).expect("still installed");
        assert_eq!(installed.commit, rev.to_string().repeat(40));
        assert_eq!(installed.source, "file:///home/ada/ports");
    }
}

#[test]
fn expanding_file_access_needs_review_even_with_the_same_capability() {
    let id = "org.example.files";
    let mut fetched = fetched_plugin(id, "Files", &["fs.full"]);
    fetched.source = "file:///home/ada/files".into();
    let (mut app, _held) = marketplace_with(&[(&fetched, "Files", &["fs.full"])]);
    let plugins = app.state.plugins.as_mut().unwrap();
    plugins.install(&fetched.clone().into_package()).unwrap();
    let ask = || Ask::Update {
        id: id.into(),
        listed: false,
    };

    fetched.rev = "b".repeat(40);
    app.plugins_marketplace_fetched(
        ask(),
        fetched.source.clone(),
        fetched.clone(),
        &mut Vec::new(),
    );
    assert_eq!(app.plugins_page().plugin(id).unwrap().commit, fetched.rev);
    let mut manifest: serde_json::Value = toml::from_str(&fetched.manifest).unwrap();
    manifest["permissions"]["files"] = serde_json::json!({"write":true, "scope":"disk"});
    fetched.manifest = value_to_toml(&manifest);
    fetched.rev = "c".repeat(40);
    app.plugins_marketplace_fetched(
        ask(),
        fetched.source.clone(),
        fetched.clone(),
        &mut Vec::new(),
    );
    assert_eq!(
        app.plugins_page().progress.get(id),
        Some(&Progress::Waiting)
    );
    assert_eq!(
        app.plugins_page().plugin(id).unwrap().commit,
        "b".repeat(40)
    );
    app.plugins_page_request(Request::Confirm);
    app.plugins_page_request(Request::Write);
    assert_eq!(app.plugins_page().plugin(id).unwrap().commit, fetched.rev);
}

#[test]
fn a_url_update_cannot_install_another_id_or_gain_blocking_without_review() {
    let id = "org.example.alpha";
    let mut original = fetched_plugin(id, "Alpha", &["messages.intercept"]);
    let (mut app, _directory) = marketplace_with(&[(&original, "Alpha", &["messages.intercept"])]);
    original.source = "file:///home/ada/ports".into();
    app.state
        .plugins
        .as_mut()
        .unwrap()
        .install(&original.clone().into_package())
        .unwrap();
    let other = fetched_plugin("org.example.other", "Other", &[]);
    let ask = || Ask::Update {
        id: id.into(),
        listed: false,
    };
    app.plugins_marketplace_fetched(ask(), original.source.clone(), other, &mut Vec::new());
    assert!(matches!(
        app.plugins_page().progress.get(id),
        Some(Progress::Failed(_))
    ));
    assert_eq!(app.plugins_page().installed.len(), 1);
    let mut changed = original;
    changed.rev = "b".repeat(40);
    let mut manifest: serde_json::Value = toml::from_str(&changed.manifest).unwrap();
    manifest["on_failure"] = serde_json::json!("block");
    changed.manifest = value_to_toml(&manifest);
    assert!(changed.review().blocks);
    app.plugins_marketplace_fetched(ask(), changed.source.clone(), changed, &mut Vec::new());
    assert_eq!(
        app.plugins_page().progress.get(id),
        Some(&Progress::Waiting)
    );
    assert_eq!(
        app.plugins_page().plugin(id).unwrap().commit,
        "a".repeat(40)
    );
}

/// A registry holding one plugin, for the page's own tests: the entries
/// and the icons a closed page has to let go of.
fn registry(icon: Option<Vec<u8>>) -> icebreak_app_state::plugins::marketplace::Catalog {
    let mut written = serde_json::json!({
        "api": 1,
        "id": "com.example.word-filter",
        "name": "Word Filter",
        "version": "1.4.0",
        "repo": "https://codeberg.org/ada/word-filter",
        "path": "",
        "rev": "a".repeat(40),
        "sha256": "0".repeat(64),
        "source": "https://codeberg.org/ada/word-filter",
        "license": "MIT"
    });
    let mut icons = Vec::new();
    if let Some(bytes) = icon {
        written["icon"] = serde_json::json!("icons/com.example.word-filter.webp");
        icons.push(("icons/com.example.word-filter.webp".to_owned(), bytes));
    }
    icebreak_app_state::plugins::marketplace::Catalog::read(
        marketplace::REGISTRY,
        &"a".repeat(40),
        "api = 1\nplugins = [\"com.example.word-filter\"]\ndelisted = []\n",
        &[(
            "plugins/com.example.word-filter.toml".to_owned(),
            value_to_toml(&written),
        )],
        &icons,
    )
    .expect("a registry")
}

/// A WebP header for a 128 by 128 picture, which is what a listing's icon
/// is measured by.
fn webp_fixture() -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&22u32.to_le_bytes());
    bytes.extend_from_slice(b"WEBP");
    bytes.extend_from_slice(b"VP8X");
    bytes.extend_from_slice(&10u32.to_le_bytes());
    bytes.push(0);
    bytes.extend_from_slice(&[0, 0, 0]);
    bytes.extend_from_slice(&[127, 0, 0]);
    bytes.extend_from_slice(&[127, 0, 0]);
    bytes
}
/// The registry as it stood when `rev` was the newest commit of `fetched`.
fn registry_at(
    fetched: &installing::Fetched,
    rev: &str,
) -> icebreak_app_state::plugins::marketplace::Catalog {
    let id = fetched.id.to_string();
    let written = value_to_toml(&serde_json::json!({
        "api": 1, "id": id, "name": "Alpha", "version": "1.0.0",
        "repo": "https://codeberg.org/ada/sample", "path": "",
        "rev": rev,
        "sha256": icebreak_app_state::plugins::store::sha256(fetched.module.as_deref().unwrap_or_default()),
        "source": "https://codeberg.org/ada/sample", "license": "MIT",
        "permissions": { "capabilities": ["storage"], "network": [] }
    }));
    icebreak_app_state::plugins::marketplace::Catalog::read(
        marketplace::REGISTRY,
        &"a".repeat(40),
        &value_to_toml(&serde_json::json!({ "api": 1, "plugins": [id], "delisted": [] })),
        &[(format!("plugins/{id}.toml"), written)],
        &[],
    )
    .expect("a registry")
}

/// The commits an update has asked for, as the addresses it fetches name them.
fn asked_revs(app: &Application) -> Vec<String> {
    app.plugin_page
        .asks
        .keys()
        .filter_map(|url| url.split('@').nth(1))
        .map(|rest| rest.chars().take(1).collect())
        .collect()
}

/// An update goes by what the registry says now: the copy read when the page
/// opened is read again first once it is a minute old, and the update is for
/// the commit the new copy pins; a copy just read is used as it is.
#[test]
fn an_update_reads_a_stale_registry_again_first() {
    let fetched = fetched_plugin("org.example.alpha", "Alpha", &["storage"]);
    let (mut app, _directory) = marketplace_with(&[(&fetched, "Alpha", &["storage"])]);
    let old = std::time::Duration::from_secs(120);

    // Read just now: no second read, the update starts from this copy.
    app.plugin_page.read_at = Some(std::time::Instant::now());
    app.plugins_page_request(Request::Update {
        plugin: "org.example.alpha".into(),
    });
    assert!(!app.plugin_page.refreshing, "a fresh copy is used as it is");
    assert_eq!(asked_revs(&app), ["a"], "it asked for the commit it lists");
    app.plugin_page.asks.clear();
    app.plugin_page.progress.clear();

    // Two minutes old, and a newer commit published since.
    app.plugin_page.read_at = std::time::Instant::now().checked_sub(old);
    app.plugins_page_request(Request::Update {
        plugin: "org.example.alpha".into(),
    });
    assert!(app.plugin_page.refreshing, "the registry is read again");
    assert!(
        app.plugin_page.asks.is_empty(),
        "and nothing is fetched before it lands"
    );
    assert_eq!(
        app.plugins_page().progress.get("org.example.alpha"),
        Some(&Progress::Fetching),
        "the row says it is on its way"
    );
    // Update all pressed meanwhile waits on the same read.
    app.plugins_page_request(Request::UpdateAll);
    assert_eq!(app.plugin_page.after_refresh.len(), 2);

    let newer = registry_at(&fetched, &"b".repeat(40));
    let _ = app.plugins_catalog_read(marketplace::REGISTRY.into(), Ok(Box::new(newer)));
    assert!(!app.plugin_page.refreshing);
    assert!(app.plugin_page.after_refresh.is_empty());
    assert_eq!(
        asked_revs(&app),
        ["b"],
        "the update is for the newer commit"
    );
    assert!(
        app.plugin_page.read_at.is_some_and(|at| at.elapsed() < old),
        "the new copy is a fresh one"
    );
}

/// A second read that fails leaves the copy the page has, and the update
/// goes by it with a word, rather than hanging.
#[test]
fn a_failed_second_read_updates_from_the_copy_held() {
    let fetched = fetched_plugin("org.example.alpha", "Alpha", &["storage"]);
    let (mut app, _directory) = marketplace_with(&[(&fetched, "Alpha", &["storage"])]);
    app.plugin_page.read_at =
        std::time::Instant::now().checked_sub(std::time::Duration::from_secs(120));
    app.plugins_page_request(Request::Update {
        plugin: "org.example.alpha".into(),
    });
    assert!(app.plugin_page.refreshing);
    let _ = app.plugins_catalog_read(marketplace::REGISTRY.into(), Err("no route".into()));
    assert!(
        matches!(app.plugin_page.catalog, Catalog::Ready(_)),
        "the list stays"
    );
    assert_eq!(asked_revs(&app), ["a"]);
    assert!(
        app.state
            .notice
            .as_deref()
            .is_some_and(|note| note.contains("read earlier"))
    );
}

/// The window coming back to the front reads a copy of the registry some
/// minutes old again, and leaves a younger one.
#[test]
fn coming_back_to_the_page_reads_an_old_registry_again() {
    let fetched = fetched_plugin("org.example.alpha", "Alpha", &["storage"]);
    let (mut app, _directory) = marketplace_with(&[(&fetched, "Alpha", &["storage"])]);
    app.plugin_page.read_at =
        std::time::Instant::now().checked_sub(std::time::Duration::from_secs(60));
    assert!(
        app.plugins_catalog_revisit().is_empty(),
        "a minute is young"
    );
    assert!(!app.plugin_page.refreshing);
    app.plugin_page.read_at =
        std::time::Instant::now().checked_sub(std::time::Duration::from_secs(6 * 60));
    assert!(!app.plugins_catalog_revisit().is_empty());
    assert!(app.plugin_page.refreshing);
    assert!(
        matches!(app.plugin_page.catalog, Catalog::Ready(_)),
        "the list keeps its copy while it is read"
    );
}
