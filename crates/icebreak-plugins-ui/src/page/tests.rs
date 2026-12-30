use super::*;
#[test]
fn listing_and_import_warnings_cover_every_powerful_capability() {
    for cap in Capability::ALL {
        let names = [cap.as_str().to_owned()];
        assert_eq!(has_powerful(&names), cap.is_powerful(), "{cap}");
        assert_eq!(
            !powerful_lines(&names).is_empty(),
            cap.is_powerful(),
            "{cap}"
        );
    }
}

/// The camera and the screen are a kind of their own, in the danger tone
/// line by line; `network` is the network's.
#[test]
fn the_camera_and_the_screen_are_a_red_kind_of_their_own() {
    let caps =
        |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    let kinds = permission_groups(
        &caps(&["voice.control", "voice.camera", "voice.screen", "network"]),
        &[],
    );
    let said: Vec<Reach> = kinds.iter().map(|kind| kind.reach).collect();
    assert_eq!(said, [Reach::Network, Reach::Sound, Reach::Camera]);
    let camera = &kinds[2];
    assert!(camera.danger());
    assert!(camera.lines.iter().all(|(_, tone)| *tone == Tone::Danger));
    assert_eq!(camera.lines.len(), 2);
    assert!(
        !kinds[1].danger(),
        "the microphone and speakers' line isn't"
    );
}

/// A row's icons are the kinds of what a plugin can do, each with the
/// review's own sentences, and a plugin with a powerful permission has a
/// chip that says so.
#[test]
fn a_plugins_permissions_fall_in_a_few_kinds_with_the_reviews_words() {
    let caps =
        |names: &[&str]| -> Vec<String> { names.iter().map(|name| (*name).to_owned()).collect() };
    assert_eq!(
        permission_groups(&caps(&["storage", "servers.read"]), &[])[0].reach,
        Reach::Other
    );
    let kinds = permission_groups(
        &caps(&[
            "messages.read",
            "messages.send",
            "files.save",
            "audio.play",
            "net.any",
        ]),
        &["api.example.com".to_owned()],
    );
    let said: Vec<Reach> = kinds.iter().map(|kind| kind.reach).collect();
    assert_eq!(
        said,
        [
            Reach::Reads,
            Reach::Sends,
            Reach::Network,
            Reach::Sound,
            Reach::Files
        ]
    );
    assert_eq!(
        kinds[0].lines,
        [("Reads your messages".to_owned(), Tone::Strong)]
    );
    assert_eq!(
        kinds[2].lines,
        [
            ("Can send your data to any website".to_owned(), Tone::Danger),
            ("Connects to api.example.com".to_owned(), Tone::Normal)
        ]
    );
    assert!(
        kinds[2].danger() && !kinds[0].danger(),
        "net.any is in the danger tone"
    );
    // Only the powerful tier gets the chip, and with the review's sentence.
    assert!(powerful_lines(&caps(&["messages.read", "profile.write"])).is_empty());
    assert_eq!(
        powerful_lines(&caps(&["messages.read", "fs.full"])),
        ["Reads every file in your home folder or disk"]
    );
}

fn texts(lines: &[Line]) -> Vec<&str> {
    lines.iter().map(|line| line.text.as_str()).collect()
}

#[test]
fn every_capability_but_the_network_has_words_of_its_own_in_the_review() {
    // `network` and `network.local` are said by their hosts and port.
    for each in icebreak_plugin_api::capability::Capability::ALL
        .into_iter()
        .filter(|each| !matches!(each.as_str(), "network" | "network.local"))
    {
        let (text, _) = capability(each.as_str());
        assert!(
            !text.starts_with("Uses "),
            "{each} has no sentence of its own: {text}"
        );
    }
    assert_eq!(
        capability("net.socket").1,
        Tone::Danger,
        "the powerful tier in red"
    );
    assert_eq!(
        capability("links.offer").1,
        Tone::Strong,
        "what you click reaches it"
    );
    let (line, tone) = capability("voice.soundboard");
    assert_eq!(tone, Tone::Danger);
    assert!(line.contains("everyone in the call hears"), "{line}");
    assert!(capability("sounds.replace").0.contains("how loud"));
}

#[test]
fn a_review_that_asks_for_nothing_risky_says_so() {
    let review = |capabilities: &[&str], network: &[&str]| Review {
        capabilities: capabilities.iter().map(ToString::to_string).collect(),
        network: network.iter().map(ToString::to_string).collect(),
        ..Review::default()
    };
    assert!(!review(&[], &[]).risky());
    assert!(!review(&["storage", "ui.modify", "audio.play"], &[]).risky());
    assert!(review(&["messages.read"], &[]).risky(), "it reads");
    assert!(review(&["storage"], &["api.example.com"]).risky(), "a host");
    assert!(review(&["files.save"], &[]).risky(), "your files");
    assert!(
        review(&["somethingnew"], &[]).risky(),
        "what isn't known harmless is not"
    );
    let mut powerful = review(&["storage"], &[]);
    powerful.powerful.push("Reads any folder".into());
    assert!(powerful.risky());
}

#[test]
fn a_selections_run_is_over_when_every_row_has_its_answer() {
    let row = |state| BulkRow {
        id: "a".into(),
        name: "A".into(),
        state,
    };
    let bulk = Bulk {
        rows: vec![
            row(BulkState::Installed),
            row(BulkState::Skipped("already installed".into())),
            row(BulkState::Failed("why".into())),
        ],
        turn_on: true,
    };
    assert!(bulk.finished());
    assert_eq!(bulk.counts(), (1, 1, 1));
    let running = Bulk {
        rows: vec![row(BulkState::Installed), row(BulkState::Fetching)],
        turn_on: false,
    };
    assert!(!running.finished());
}

#[test]
fn capabilities_read_in_plain_words_with_the_risky_combination_called_out() {
    let lines = permission_lines(
        &["messages.read".into(), "storage".into()],
        &["api.example.com".into(), "*.cdn.example.com".into()],
    );
    assert_eq!(
        texts(&lines),
        [
            "Reads your messages",
            "Keeps its own data",
            "Connects to api.example.com",
            "Connects to *.cdn.example.com",
            "It reads your messages and connects to api.example.com and *.cdn.example.com, so it could send your messages to those servers.",
        ]
    );
    assert_eq!(lines[0].tone, Tone::Strong);
    assert_eq!(lines[4].tone, Tone::Warning);
    assert_eq!(lines[4].permission, None);
    assert_eq!(
        lines[0].permission, None,
        "a manifest's own capability has nothing to take back"
    );
    let asked = permission_lines(&["profile.write".into(), "fs.folder".into()], &[]);
    assert!(
        asked.iter().all(|line| line.permission.is_some()),
        "an answered one has Revoke"
    );
    // Without a host, reading messages is one line, and nothing more.
    assert_eq!(
        texts(&permission_lines(&["messages.read".into()], &[])),
        ["Reads your messages"]
    );
}

/// What Copy puts on the clipboard says more than the pane: who the plugin
/// is, why it is where it is, and every line it logged, in one block.
#[test]
fn a_plugins_report_is_what_a_person_pastes_when_asking_why() {
    let plugin = Installed {
        id: "local.ping".into(),
        name: "Ping".into(),
        version: "0.1.0".into(),
        enabled: true,
        status: Status::Suspended(Suspension::Failed(
            "the helper didn't answer its load request within 10 s".into(),
        )),
        origin: Origin::Folder,
        source: "file:///home/someone/plugins".into(),
        commit: "0123456789abcdef".into(),
        capabilities: vec!["messages.read".into()],
        grants: vec![Grant {
            host: "api.example.com".into(),
            declared: true,
            allowed: true,
            remembered: true,
        }],
        memory_pages: 64,
        log: vec![LogLine {
            at: "19:03:43".into(),
            text: "icebreak: the helper didn't answer its load request within 10 s".into(),
            error: true,
        }],
        ..Installed::default()
    };
    let report = plugin.report();
    for wanted in [
        "Ping",
        "local.ping",
        "Suspended: the helper didn't answer its load request within 10 s",
        "Enabled: yes",
        "folder",
        "file:///home/someone/plugins",
        "01234567",
        "Uses up to 4 MiB of memory",
        "messages.read",
        "api.example.com",
        "19:03:43",
    ] {
        assert!(report.contains(wanted), "{wanted} is in:\n{report}");
    }
    // A plugin that logged nothing says so rather than leaving the section
    // out, so the report's shape doesn't depend on what happened.
    let quiet = Installed::default().report();
    assert!(quiet.contains("Log:\n  (nothing this session)"), "{quiet}");
}

#[test]
fn a_plugins_page_words_its_grants_and_warns_only_of_hosts_it_may_reach() {
    let plugin = Installed {
        capabilities: vec!["messages.read".into()],
        grants: vec![
            Grant {
                host: "api.example.com".into(),
                declared: true,
                allowed: true,
                remembered: true,
            },
            Grant {
                host: "tracker.example.net".into(),
                declared: false,
                allowed: false,
                remembered: true,
            },
        ],
        ..Installed::default()
    };
    assert_eq!(
        texts(&plugin.permission_lines()),
        [
            "Reads your messages",
            "Connects to api.example.com",
            "Never asks again for tracker.example.net",
            "It reads your messages and connects to api.example.com, so it could send your messages to that server.",
        ]
    );
}

#[test]
fn background_sending_says_it_can_get_an_account_banned_in_the_danger_tone() {
    let (text, tone) = capability("messages.send.background");
    assert_eq!(text, BACKGROUND_SEND);
    assert!(text.contains("can get your Discord account banned"));
    assert_eq!(tone, Tone::Danger);
}

#[test]
fn hearing_every_key_is_said_in_the_danger_tone_and_is_risky() {
    let (text, tone) = capability("keys.read");
    assert_eq!(
        text,
        "Sees which keys you press anywhere in Icebreak (not what you type into other apps)"
    );
    assert_eq!(tone, Tone::Danger);
    let review = Review {
        capabilities: vec!["keys.read".into(), "audio.play".into()],
        ..Review::default()
    };
    assert!(review.risky(), "what you type could be spelled out from it");
}

#[test]
fn sound_and_speech_share_a_line() {
    let lines = permission_lines(&["audio.play".into(), "audio.speak".into()], &[]);
    assert_eq!(texts(&lines), ["Plays sounds and speech"]);
}

#[test]
fn marketplace_rows_sum_up_what_a_plugin_reaches() {
    let strings = |items: &[&str]| {
        items
            .iter()
            .map(|&item| item.to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        reach(
            &strings(&["messages.read", "messages.intercept"]),
            &strings(&["api.example.com"])
        ),
        "messages, 1 host"
    );
    assert_eq!(reach(&[], &strings(&["a.example", "b.example"])), "2 hosts");
    assert_eq!(reach(&[], &[]), "no permissions");
}

#[test]
fn statuses_and_errors_are_said_plainly() {
    assert_eq!(
        Status::Suspended(Suspension::OutOfMemory).text(),
        "Suspended: ran out of memory"
    );
    assert_eq!(
        FetchError::NoManifest.text(),
        "That repository has no icebreak-plugin.toml."
    );
    assert_eq!(
        FetchError::LfsPointer("plugin.js".into()).text(),
        "plugin.js is a Git LFS pointer; check in the file itself."
    );
    assert_eq!(
        memory(256),
        ("Uses up to 16 MiB of memory".into(), Tone::Normal)
    );
    assert_eq!(memory(512).1, Tone::Warning);
}

/// Update all brings every plugin with an update to it, except one that
/// would ask for more than it had, which stays for its own review; the
/// plugin's switch is as it was.
#[test]
fn update_all_updates_those_that_ask_for_nothing_new() {
    let mut fixture = Fixture::new();
    let asking = Installed {
        id: "com.example.asks".into(),
        version: "1.0.0".into(),
        update: Some(Update {
            version: "2.0.0".into(),
            changes: String::new(),
            adds: vec!["net.any".into()],
        }),
        ..Installed::default()
    };
    fixture.view.installed.push(asking);
    let before: Vec<(String, bool)> = fixture
        .view
        .installed
        .iter()
        .map(|plugin| (plugin.id.clone(), plugin.enabled))
        .collect();
    assert!(
        fixture
            .view
            .installed
            .iter()
            .filter(|plugin| plugin.update.is_some())
            .count()
            >= 2
    );
    fixture.request(Request::UpdateAll);
    let waiting: Vec<&str> = fixture
        .view
        .installed
        .iter()
        .filter(|plugin| plugin.update.is_some())
        .map(|plugin| plugin.id.as_str())
        .collect();
    assert_eq!(
        waiting,
        ["com.example.asks"],
        "only the one that asks is left"
    );
    let word_filter = fixture
        .view
        .plugin("com.example.word-filter")
        .expect("installed");
    assert_eq!(word_filter.version, "1.5.0");
    assert_eq!(word_filter.previous.as_deref(), Some("1.4.0"));
    let after: Vec<(String, bool)> = fixture
        .view
        .installed
        .iter()
        .map(|plugin| (plugin.id.clone(), plugin.enabled))
        .collect();
    assert_eq!(before, after, "no switch moved");
}

#[test]
fn the_fixture_installs_from_a_url_only_after_the_review() {
    let mut fixture = Fixture::new();
    let before = fixture.view().installed.len();
    fixture.request(Request::Find {
        url: "https://codeberg.org/someone/lfs".into(),
    });
    assert!(matches!(
        fixture.view().find,
        Find::Failed {
            error: FetchError::LfsPointer(_),
            ..
        }
    ));
    fixture.request(Request::Find {
        url: "http://example.com/plugin".into(),
    });
    assert!(matches!(
        fixture.view().find,
        Find::Failed {
            error: FetchError::NotHttps,
            ..
        }
    ));
    fixture.request(Request::Find {
        url: "https://codeberg.org/someone/auto-reply".into(),
    });
    let Find::Review(review) = &fixture.view().find else {
        panic!("no review");
    };
    assert_eq!(review.name, "Auto Reply");
    assert!(!review.reviewed);
    assert_eq!(fixture.view().installed.len(), before);
    fixture.request(Request::Confirm);
    assert!(matches!(fixture.view().find, Find::Idle));
    assert_eq!(fixture.view().installed.len(), before + 1);
    fixture.request(Request::Uninstall {
        plugin: "com.example.auto-reply".into(),
        delete_data: true,
    });
    assert_eq!(fixture.view().installed.len(), before);
}

#[test]
fn the_catalog_lives_only_while_the_page_is_open() {
    let mut fixture = Fixture::new();
    assert!(matches!(fixture.view().catalog, Catalog::Unloaded));
    fixture.request(Request::LoadCatalog);
    assert!(matches!(fixture.view().catalog, Catalog::Ready(_)));
    fixture.request(Request::Close);
    assert!(matches!(fixture.view().catalog, Catalog::Unloaded));
}

#[test]
fn a_sandbox_that_is_partly_on_says_what_is_missing() {
    let missing = |report: &str| {
        let page = Advanced {
            sandbox_report: report.to_owned(),
            ..Advanced::default()
        };
        page.sandbox_partly().map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(
        missing(
            "plugin helper 0.1.0, android\nsandbox: incomplete\napplied:\n  seccomp\nmissing:\n  no Landlock\n  no job"
        ),
        ["no Landlock", "no job"]
    );
    assert!(missing("applied: nothing\nmissing:\n  no Landlock").is_empty());
    assert!(missing("applied:\n  landlock v12\n  seccomp").is_empty());
}
