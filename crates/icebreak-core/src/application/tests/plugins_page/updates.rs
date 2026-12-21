use super::*;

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
