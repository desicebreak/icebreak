use super::*;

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
                    Some(include_bytes!("../../../../../../testing/plugins/echo.luau").to_vec());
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
