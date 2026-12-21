use super::*;

#[test]
fn the_first_crash_backs_off_briefly_and_the_third_gives_up() {
    let mut restarts = Restarts::new();
    let now = Instant::now();
    assert_eq!(
        restarts.crashed(now),
        Next::After(Duration::from_millis(limits::RESTART_BACKOFF_MS[0]))
    );
    assert_eq!(
        restarts.crashed(now),
        Next::After(Duration::from_millis(limits::RESTART_BACKOFF_MS[1]))
    );
    match restarts.crashed(now) {
        Next::Off(reason) => assert!(reason.contains("3 times"), "{reason}"),
        other => panic!("three crashes in a row should give up, not {other:?}"),
    }
}

#[test]
fn crashes_older_than_the_window_are_forgotten() {
    let mut restarts = Restarts::new();
    let start = Instant::now();
    let window = Duration::from_millis(limits::CRASH_WINDOW_MS);
    for _ in 0..(limits::MAX_CRASHES - 1) {
        assert!(matches!(restarts.crashed(start), Next::After(_)));
    }
    // One more crash, but a window later: the count starts over.
    assert!(matches!(
        restarts.crashed(start + window + Duration::from_millis(1)),
        Next::After(_)
    ));
}

#[test]
fn the_helper_is_looked_for_beside_the_running_program() {
    // The path a packaged Icebreak looks for, without needing the helper to
    // be there: the directory is the test binary's, which plainly exists.
    let directory = running_dir().expect("the test binary has a directory");
    assert!(directory.is_dir(), "{}", directory.display());
    assert!(directory.join(PROGRAM).starts_with(&directory));
}

#[test]
fn the_job_ceiling_is_the_budget_plus_the_headroom() {
    assert_eq!(job_memory_limit(2048 << 20), (2048 + 256) << 20);
    assert_eq!(job_memory_limit(u64::MAX), u64::MAX, "it saturates");
}

#[test]
fn the_environment_holds_only_what_the_helper_needs() {
    let pairs = environment();
    let keys: Vec<&str> = pairs.iter().map(|(key, _)| key.to_str().unwrap()).collect();
    assert_eq!(keys[0], "RAYON_NUM_THREADS");
    for key in &keys {
        assert!(
            ["RAYON_NUM_THREADS", "ICEBREAK_LOG"].contains(key)
                || (cfg!(windows) && WINDOWS_ENVIRONMENT.contains(key)),
            "{key} leaked into the helper's environment"
        );
    }
}

#[test]
fn the_windows_environment_has_the_profile_folders_and_no_secrets() {
    for key in [
        "SystemRoot",
        "USERPROFILE",
        "LOCALAPPDATA",
        "TEMP",
        "TMP",
        "APPDATA",
    ] {
        assert!(WINDOWS_ENVIRONMENT.contains(&key), "{key}");
    }
    for key in WINDOWS_ENVIRONMENT {
        let upper = key.to_ascii_uppercase();
        assert!(
            !upper.contains("TOKEN") && !upper.contains("KEY") && upper != "PATH",
            "{key}"
        );
    }
}

/// A helper that is given a real program and a budget comes up with the two
/// pipes and a process id, on this platform's ordinary path.
#[test]
fn a_launched_process_has_pipes_and_an_id() {
    let (program, arguments): (&str, &[&str]) = if cfg!(windows) {
        ("cmd.exe", &["/c", "exit"])
    } else {
        ("/bin/sh", &["-c", "exit 0"])
    };
    let folder = tempfile::tempdir().expect("a folder");
    let confine = Confine {
        store: folder.path().join("store"),
        cache: folder.path().join("cache"),
        memory_bytes: 256 << 20,
    };
    std::fs::create_dir_all(&confine.store).unwrap();
    std::fs::create_dir_all(&confine.cache).unwrap();
    let arguments: Vec<OsString> = arguments.iter().map(OsString::from).collect();
    let mut helper = plain(
        Path::new(program),
        &arguments,
        &environment(),
        Stderr::Null,
        &confine,
    )
    .expect("a shell starts");
    assert!(helper.child.id() > 0);
    let status = helper.child.wait().expect("it ends");
    assert!(status.success(), "{status:?}");
    drop(helper.stdin);
    drop(helper.stdout);
}

#[test]
fn the_self_test_tries_the_appcontainer_first_then_ever_lighter_starts() {
    assert_eq!(
        START_PLAN[0],
        Start {
            container: true,
            level: 0
        }
    );
    // Without the container, the token steps still come before nothing.
    assert_eq!(
        START_PLAN[1..],
        [
            Start {
                container: false,
                level: 0
            },
            Start {
                container: false,
                level: 1
            },
            Start {
                container: false,
                level: 2
            },
        ]
    );
}

#[test]
fn each_start_says_plainly_what_the_helper_got() {
    assert!(
        START_PLAN[0]
            .describe()
            .contains("in an AppContainer and a job")
    );
    // Level 0 outside the container says what the helper tries, never
    // that Low integrity is on: the probe may leave it off.
    assert!(START_PLAN[1].describe().contains("outside an AppContainer"));
    assert!(START_PLAN[1].describe().contains("trying Low integrity"));
    assert!(!START_PLAN[1].describe().contains("at Low integrity"));
    assert!(START_PLAN[2].describe().contains("privileges kept"));
    assert!(START_PLAN[3].describe().contains("job only"));
    let texts: Vec<&str> = START_PLAN.iter().map(|start| start.describe()).collect();
    for (index, text) in texts.iter().enumerate() {
        assert!(!texts[..index].contains(text), "{text} said twice");
    }
}

#[test]
fn an_appcontainer_start_writes_a_cache_of_its_own() {
    let base = Confine {
        store: PathBuf::from("data").join("store"),
        cache: PathBuf::from("data").join("cache"),
        memory_bytes: 7,
    };
    let contained = confine_for(&base, START_PLAN[0]);
    assert_eq!(contained.cache, base.cache.join("appcontainer"));
    assert_eq!(contained.store, base.store);
    for start in &START_PLAN[1..] {
        assert_eq!(confine_for(&base, *start), base);
    }
}

#[test]
fn a_container_that_died_at_start_says_so_with_its_exit_code() {
    // Round 3 on Windows 10: the container was made, the helper died in
    // DLL start-up and printed nothing.
    let run = SelfTestRun {
        output: String::new(),
        exit: Some(0xC000_0142),
        stderr: String::new(),
        contained: true,
        container_failure: None,
    };
    assert!(!run.read_store());
    let line = failed_start_line("level 0 in an AppContainer", &run);
    assert!(
        line.starts_with(
            "level 0 in an AppContainer: the helper ended before it reported anything"
        ),
        "{line}"
    );
    assert!(line.contains("0xC0000142"), "{line}");
    assert!(line.contains("STATUS_DLL_INIT_FAILED"), "{line}");
    assert!(!line.contains("could not be made"), "{line}");
    assert!(!line.contains("could not read the plugin store"), "{line}");
}

#[test]
fn a_container_not_made_names_why_and_what_ran_instead() {
    let run = SelfTestRun {
        output: "applied=job\nstore=ERR Access is denied.".to_owned(),
        exit: Some(0),
        stderr: "a warning".to_owned(),
        contained: false,
        container_failure: Some("error 203".to_owned()),
    };
    let line = failed_start_line("level 0 in an AppContainer", &run);
    assert!(line.contains("could not be made (error 203)"), "{line}");
    assert!(line.contains("ran without one"), "{line}");
    assert!(line.contains("could not read the plugin store"), "{line}");
    assert!(line.contains("store=ERR Access is denied."), "{line}");
    assert!(line.contains("its last error output: a warning"), "{line}");
}

#[test]
fn an_unknown_exit_code_is_still_written_out() {
    let run = SelfTestRun {
        exit: Some(7),
        ..SelfTestRun::default()
    };
    let line = failed_start_line("level 1 without an AppContainer", &run);
    assert!(line.contains("exit code 0x00000007)"), "{line}");
    assert_eq!(exit_meaning(7), "");
    assert!(
        SelfTestRun {
            output: "applied=\nstore=ok\n".to_owned(),
            ..SelfTestRun::default()
        }
        .read_store()
    );
}

#[test]
fn a_self_test_in_a_container_is_told_by_its_applied_line() {
    assert!(ran_in_container(
        "applied=job,one process,token: integrity 0x1000, appcontainer true,appcontainer,no child processes\nstore=ok"
    ));
    // The token summary's words are not the part's name.
    assert!(!ran_in_container(
        "applied=job,token: integrity 0x2000, appcontainer false,low integrity\nmissing=the helper runs outside an AppContainer\nstore=ok"
    ));
    assert!(!ran_in_container("store=ok"));
}
