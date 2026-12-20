use super::*;

fn on(plugins: &[(&str, &str)]) -> BTreeMap<String, String> {
    plugins
        .iter()
        .map(|(id, name)| ((*id).to_owned(), (*name).to_owned()))
        .collect()
}

fn change(plugin: &str, how: How) -> Change {
    Change {
        plugin: plugin.to_owned(),
        name: String::new(),
        how,
        at: 0,
    }
}

#[test]
fn a_session_that_ends_cleanly_leaves_nothing() {
    let folder = tempfile::tempdir().expect("folder");
    let session = Session::begin(folder.path(), on(&[("a.one", "One")]));
    assert!(session.path().exists(), "written while a plugin is on");
    session.end();
    assert!(!session.path().exists());
    assert!(!session.path().with_extension("lock").exists());
    assert_eq!(previous(folder.path()), None, "nothing to report");
}

#[test]
fn nothing_is_written_while_no_plugin_is_on() {
    let folder = tempfile::tempdir().expect("folder");
    let session = Session::begin(folder.path(), BTreeMap::new());
    assert!(
        !folder.path().join(SESSIONS).exists(),
        "no folder for nothing"
    );
    session.changed("a.one", "One", How::TurnedOn);
    session.set_on(on(&[("a.one", "One")]));
    assert!(session.path().exists(), "the first plugin on writes it");
    session.end();
}

#[test]
fn a_session_still_running_is_not_reported() {
    let folder = tempfile::tempdir().expect("folder");
    let session = Session::begin(folder.path(), on(&[("a.one", "One")]));
    // Another process's view: copy the files under a stem that isn't
    // this process's own, and hold the copy's lock as that process would.
    let other = folder.path().join(SESSIONS).join("1-1.toml");
    std::fs::copy(session.path(), &other).expect("copied");
    let held = File::create(other.with_extension("lock")).expect("lock");
    held.try_lock().expect("held");
    assert_eq!(previous(folder.path()), None, "its lock is held: running");
    assert!(other.exists(), "and its files stay");
    drop(held);
    let found = previous(folder.path()).expect("let go: it died");
    assert_eq!(found.on, on(&[("a.one", "One")]));
    assert!(!other.exists(), "read once, then gone");
    session.end();
}

#[test]
fn an_unclean_exit_is_found_with_its_evidence() {
    let folder = tempfile::tempdir().expect("folder");
    let session = Session::begin(folder.path(), on(&[("a.one", "One"), ("b.two", "Two")]));
    session.changed("b.two", "Two", How::TurnedOn);
    // The process dies: its record stays and its lock is let go. Here the
    // session is only forgotten, so it is renamed as another process's.
    let dead = folder.path().join(SESSIONS).join("7-7.toml");
    std::fs::copy(session.path(), &dead).expect("copied");
    let found = previous(folder.path()).expect("an unclean exit");
    let crash = found.blame().expect("plugins were on");
    assert_eq!(crash.plugin.as_deref(), Some("b.two"));
    assert_eq!(crash.why, Some(Why::TurnedOn));
    assert_eq!(crash.sentence(), "The last plugin you turned on was Two.");
    session.end();
}

#[test]
fn blame_follows_the_strongest_evidence() {
    let mut record = Record {
        on: on(&[("a.one", "One"), ("b.two", "Two"), ("c.three", "Three")]),
        changed: vec![
            change("a.one", How::TurnedOn),
            change("c.three", How::Updated),
            // Turned on and off again: not on when it died.
            change("gone.plugin", How::TurnedOn),
        ],
        faulted: vec![Fault {
            plugin: "a.one".into(),
            name: String::new(),
        }],
        ..Record::default()
    };
    let crash = record.blame().expect("named");
    assert_eq!(
        crash.plugin.as_deref(),
        Some("c.three"),
        "the last change still on"
    );
    assert_eq!(crash.why, Some(Why::Updated));
    assert_eq!(crash.sentence(), "The last plugin you updated was Three.");

    record.panicked = Some(Panicked {
        plugin: Some("a.one".into()),
        ..Panicked::default()
    });
    let crash = record.blame().expect("named");
    assert_eq!(
        crash.plugin.as_deref(),
        Some("a.one"),
        "a panic beats a change"
    );
    assert_eq!(crash.why, Some(Why::Panicked));

    record.hung = Some(Hang {
        plugin: "b.two".into(),
        name: String::new(),
        seconds: 12,
    });
    let crash = record.blame().expect("named");
    assert_eq!(
        crash.plugin.as_deref(),
        Some("b.two"),
        "a hang beats everything"
    );
    assert_eq!(
        crash.sentence(),
        "It stopped responding for 12 s while it handled Two."
    );

    // A panic outside any plugin's answer names nobody by itself.
    let record = Record {
        on: on(&[("a.one", "One")]),
        panicked: Some(Panicked::default()),
        faulted: vec![Fault {
            plugin: "a.one".into(),
            name: String::new(),
        }],
        ..Record::default()
    };
    let crash = record.blame().expect("named");
    assert_eq!(
        crash.why,
        Some(Why::Faulted),
        "the helper's report is evidence"
    );
}

#[test]
fn no_evidence_names_nobody_and_no_plugin_on_asks_nothing() {
    let record = Record {
        on: on(&[("a.one", "One"), ("b.two", "Two")]),
        // Turned on in that session, then off again.
        changed: vec![change("c.three", How::TurnedOn)],
        ..Record::default()
    };
    let crash = record.blame().expect("plugins were on");
    assert_eq!(crash.plugin, None, "nothing points at one");
    assert_eq!(crash.on, 2);
    assert_eq!(
        crash.sentence(),
        "2 plugins were on, and nothing points at one of them."
    );
    assert_eq!(Record::default().blame(), None, "no plugin on: not ours");
}

#[test]
fn a_long_answer_is_written_down_as_a_hang_and_cleared_when_it_ends() {
    let folder = tempfile::tempdir().expect("folder");
    let session = Session::begin(folder.path(), on(&[("a.one", "One")]));
    {
        let _handling = session.handling("a.one");
        // An inner answer doesn't take over the one in flight.
        let _inner = session.handling("b.two");
        let other_folder = tempfile::tempdir().expect("second folder");
        let other = Session::begin(other_folder.path(), on(&[("b.two", "Two")]));
        let second = other.handling("b.two");
        let now = Instant::now() + HANG_AFTER + Duration::from_secs(1);
        session.check_hang(now);
        other.check_hang(now);
        assert!(other.record().hung.is_some());
        session.check_hang(now + HANG_REWRITE);
        drop(second);
        assert!(hung_now(), "the first session is still hung");
        let written: Record =
            toml::from_str(&std::fs::read_to_string(session.path()).expect("written"))
                .expect("a record");
        let hang = written.hung.expect("the hang is on disk");
        assert_eq!(hang.plugin, "a.one");
        assert_eq!(hang.name, "One");
        assert!(hang.seconds >= (HANG_AFTER + HANG_REWRITE).as_secs());
    }
    assert_eq!(session.record().hung, None, "it answered in the end");
    assert!(!hung_now());
    {
        let _handling = session.handling("a.one");
        session.check_hang(Instant::now() + Duration::from_secs(1));
    }
    assert_eq!(session.record().hung, None, "a quick answer is no hang");
    session.end();
}

#[test]
fn a_panic_while_handling_a_plugin_names_it() {
    let folder = tempfile::tempdir().expect("folder");
    let session = Session::begin(folder.path(), on(&[("a.one", "One")]));
    {
        let _handling = session.handling("a.one");
        session.note_panic(std::thread::current().id(), "index out of bounds");
    }
    let panicked = session.record().panicked.expect("noted");
    assert_eq!(panicked.plugin.as_deref(), Some("a.one"));
    assert_eq!(panicked.name, "One");
    assert_eq!(
        session.record().blame().and_then(|crash| crash.why),
        Some(Why::Panicked)
    );
    session.end();
}

#[test]
fn the_lock_keeps_what_safe_mode_remembers_beside_what_is_installed() {
    let folder = tempfile::tempdir().expect("folder");
    let store = Store::open(folder.path()).expect("store");
    // Nothing installed: nothing to write, and no file made for it.
    store.set_safe_mode(&Kept::default()).expect("nothing");
    assert!(!store.lock_path().exists());
    std::fs::create_dir_all(store.root()).expect("folder");
    std::fs::write(
        store.lock_path(),
        "version = 1\n\n[plugins.\"a.one\"]\nenabled = true\nrev = \"x\"\n\n[plugins.\"b.two\"]\nenabled = false\n",
    )
    .expect("a lock");
    let kept = Kept {
        crash: Some(Crash {
            plugin: Some("a.one".into()),
            why: Some(Why::Hung),
            ..Crash::default()
        }),
        all_off: Some(AllOff::with(None, ["a.one".to_owned()])),
    };
    store.set_safe_mode(&kept).expect("kept");
    assert_eq!(store.safe_mode(), kept);
    let lock = store.lock().expect("still a lock file");
    assert_eq!(lock.plugins.len(), 2, "what is installed survives");
    assert_eq!(
        store
            .hold_off(&["a.one".into(), "b.two".into(), "c.gone".into()])
            .expect("held"),
        vec!["a.one".to_owned()],
        "only what was on, and installed"
    );
    let lock = store.lock().expect("a lock");
    assert!(lock.plugins.values().all(|entry| !entry.enabled));
    assert!(
        lock.plugins.values().any(|entry| entry.rev == "x"),
        "the rest of its entry stays"
    );
    store.set_safe_mode(&Kept::default()).expect("cleared");
    let text = std::fs::read_to_string(store.lock_path()).expect("text");
    assert!(!text.contains(LOCK_KEY), "an empty field goes");
}

#[test]
fn turning_all_off_twice_remembers_both_sets() {
    let first = AllOff::with(None, ["a.one".to_owned()]);
    let second = AllOff::with(Some(&first), ["b.two".to_owned()]);
    assert_eq!(second.plugins, vec!["a.one".to_owned(), "b.two".to_owned()]);
}
