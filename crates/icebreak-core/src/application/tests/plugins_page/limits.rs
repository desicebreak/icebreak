use super::*;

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
