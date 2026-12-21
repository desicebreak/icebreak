use super::*;

#[test]
fn custom_executables_match_names_or_exact_paths() {
    let title = Arc::new(GameInfo {
        id: None,
        name: "Custom".into(),
    });
    let names = vec![("Game.exe".into(), title.clone())];
    assert!(custom_match(&names, "C:\\Games\\GAME.EXE", true).is_some());
    assert!(custom_match(&names, "/games/game.exe", false).is_none());
    assert!(custom_match(&names, "/games/OtherGame.exe", true).is_none());
    let paths = vec![("C:\\Games\\Game.exe".into(), title.clone())];
    assert!(custom_match(&paths, "\\\\?\\C:\\Games\\GAME.exe", true).is_some());
    assert!(custom_match(&paths, "C:\\Other\\Game.exe", true).is_none());
    let unc = vec![("\\\\server\\games\\game.exe".into(), title.clone())];
    assert!(custom_match(&unc, "\\\\?\\UNC\\SERVER\\games\\GAME.exe", true).is_some());
    let unix = vec![("/games/game".into(), title)];
    assert!(custom_match(&unix, "/games/game", false).is_some());
    assert!(custom_match(&unix, "/other/games/game", false).is_none());
}

#[test]
fn blocked_programs_match_by_executable_or_by_the_name_shown() {
    let blocked: Vec<String> = ["Spotify.exe", "/usr/bin/browser", "Visual Studio Code"]
        .map(String::from)
        .to_vec();
    // By file name, in any case and folder on Windows.
    assert!(blocked_match(
        &blocked,
        "C:\\Music\\SPOTIFY.EXE",
        "Anything",
        true
    ));
    // By full path, which is exact elsewhere.
    assert!(blocked_match(
        &blocked,
        "/usr/bin/browser",
        "Browser",
        false
    ));
    assert!(!blocked_match(&blocked, "/opt/browser", "Browser", false));
    // By the name shown after Playing, whatever its case.
    assert!(blocked_match(
        &blocked,
        "/opt/code/code",
        "visual studio code",
        false
    ));
    // What isn't named stays, and nothing is blocked from an empty list.
    assert!(!blocked_match(
        &blocked,
        "/games/factorio",
        "Factorio",
        false
    ));
    assert!(!blocked_match(&[], "/games/factorio", "Factorio", false));
}

#[test]
fn the_blocked_list_is_trimmed_and_drops_empty_entries() {
    let mut detector = Detector::new(Catalog::default(), Vec::new());
    detector.set_blocked(&["  Spotify ".into(), String::new(), "  ".into()]);
    assert_eq!(detector.blocked, ["Spotify"]);
}

#[test]
fn detected_games_are_named_once_in_order_and_programs_not_taken_for_games_are_left_out() {
    let mut detector = Detector::new(Catalog::default(), Vec::new());
    let game = |name: &str| {
        Some(Arc::new(GameInfo {
            id: None,
            name: name.into(),
        }))
    };
    for (pid, game) in [
        (1, game("Zelda")),
        (2, game("apex")),
        (3, game("Zelda")),
        (4, None),
    ] {
        detector.known.insert(
            pid,
            Known {
                started: 0,
                fingerprint: 0,
                game,
                generation: 0,
            },
        );
    }
    assert_eq!(detector.detected(), ["apex", "Zelda"]);
}

fn found(pid: u32, started: u64, name: &str) -> Found {
    Found {
        identity: Identity { pid, started },
        game: Arc::new(GameInfo {
            id: Some(42),
            name: name.into(),
        }),
    }
}

#[test]
fn detection_is_stable_tolerates_one_miss_and_distinguishes_reused_pids() {
    let mut state = Selection::default();
    let first = state.update(vec![found(10, 100, "Game")], 300_000).unwrap();
    assert_eq!(first["timestamps"]["start"], 100_000);
    let unchanged = state
        .update(
            vec![found(10, 100, "Game"), found(20, 50, "Older")],
            300_000,
        )
        .unwrap();
    assert!(
        Arc::ptr_eq(&first, &unchanged),
        "no new JSON while the game is unchanged"
    );
    assert_eq!(state.update(vec![], 300_000), Some(first.clone()));
    assert_eq!(
        state.update(vec![found(10, 100, "Game")], 300_000),
        Some(first.clone())
    );
    assert_eq!(
        state.update(vec![found(10, 200, "Game")], 300_000),
        Some(first)
    );
    let restarted = state.update(vec![found(10, 200, "Game")], 300_000).unwrap();
    assert_eq!(restarted["timestamps"]["start"], 200_000);
    assert!(state.update(vec![], 300_000).is_some());
    assert!(state.update(vec![], 300_000).is_none());
}

#[test]
fn a_game_started_later_replaces_one_still_running() {
    // A game left running in the background, such as Roblox, gives way
    // at once to the one launched after it, then comes back when that
    // one closes.
    let mut state = Selection::default();
    let roblox = state.update([found(10, 100, "Roblox")], 300_000).unwrap();
    let minecraft = state
        .update(
            [found(10, 100, "Roblox"), found(20, 200, "Minecraft")],
            300_000,
        )
        .unwrap();
    assert_eq!(minecraft["name"], "Minecraft");
    let again = state
        .update(
            [found(10, 100, "Roblox"), found(20, 200, "Minecraft")],
            300_000,
        )
        .unwrap();
    assert!(Arc::ptr_eq(&minecraft, &again), "the newer game stays");
    assert_eq!(
        state.update([found(10, 100, "Roblox")], 300_000),
        Some(minecraft),
        "one missed scan is tolerated"
    );
    let back = state.update([found(10, 100, "Roblox")], 300_000).unwrap();
    assert_eq!(back["name"], "Roblox");
    assert_eq!(back["timestamps"], roblox["timestamps"]);
}

#[test]
fn an_rpc_exit_checks_the_fallback_without_waiting_for_two_periodic_scans() {
    let mut state = Selection::default();
    let first = state.update([found(10, 100, "Editor")], 300_000).unwrap();
    state.verify_exit();
    let still_running = state.update([found(10, 100, "Editor")], 300_000).unwrap();
    assert!(
        Arc::ptr_eq(&first, &still_running),
        "a live fallback keeps its clock"
    );
    state.verify_exit();
    let other = state.update([found(20, 200, "Music")], 300_000).unwrap();
    assert_eq!(
        other["name"], "Music",
        "a closed app is replaced on this scan"
    );
    state.verify_exit();
    assert!(state.update([], 300_000).is_none());
}

#[test]
fn ignores_runtime_helpers_launchers_and_anti_cheat() {
    for path in [
        "/usr/bin/wine64",
        "C:\\Windows\\explorer.exe",
        "/games/game/EasyAntiCheat_EOS.exe",
        "/games/game/UnityCrashHandler64.exe",
        "C:\\Steam\\steamapps\\common\\wallpaper_engine\\launcher.exe",
        "/steam/steamapps/common/Wallpaper_Engine/bin/ui32.exe",
    ] {
        assert!(ignored(path), "{path}");
    }
    assert!(!ignored("/games/Game/game.exe"));
    assert!(!ignored("/games/Factorio/bin/x64/factorio"));
}

#[test]
fn wine_uses_the_game_executable_and_preserves_spaces() {
    let args = [
        "/usr/bin/wine64",
        "--debug=helper.exe",
        "\"C:\\Program Files\\Game\\Game.EXE\"",
        "--fullscreen",
    ]
    .map(std::ffi::OsString::from);
    assert_eq!(
        wine_executable(&args).as_deref(),
        Some("C:\\Program Files\\Game\\Game.EXE")
    );
    assert!(wine_executable(&[std::ffi::OsString::from("/usr/bin/wineserver")]).is_none());
}

#[test]
#[ignore = "child process of the game detection tests"]
fn fixture_process() {
    std::env::var_os("ICEBREAK_TEST_GAME_FIXTURE").expect("test harness only");
    use std::io::Read;
    let _ = std::io::stdin().read_exact(&mut [0_u8]);
}

struct Child(std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn custom(executable: &str, name: &str) -> custom_games::CustomGame {
    custom_games::CustomGame {
        executable: executable.into(),
        name: name.into(),
    }
}

#[test]
fn scans_an_actual_game_process() {
    // Hard-link the test binary so no shell, external game or duplicate
    // large executable is needed. The fixture waits on its stdin pipe.
    let executable = std::env::current_exe().unwrap();
    let directory = tempfile::tempdir_in(executable.parent().unwrap()).unwrap();
    let name = if cfg!(target_os = "windows") {
        "icebreak_fixture_game.exe"
    } else {
        "icebreak_fixture_game"
    };
    let game = directory.path().join(name);
    std::fs::hard_link(&executable, &game).unwrap();
    let mut child = Child(
        std::process::Command::new(&game)
            .args([
                "--exact",
                "game_detection::tests::fixture_process",
                "--ignored",
            ])
            .env("ICEBREAK_TEST_GAME_FIXTURE", "1")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap(),
    );
    let rules = directory.path().join("rules.json");
    std::fs::write(
        &rules,
        serde_json::to_vec(&json!([{"id":"42", "name":"Native Fixture",
        "executables":[{"os":catalog::host_os(),"name":name,"arguments":"--exact"}]}]))
        .unwrap(),
    )
    .unwrap();
    let mut detector = Detector::new(Catalog::default(), Vec::new());
    assert!(detector.scan(crate::service::now_ms()).is_none());
    // A weekly catalogue update can add argument-dependent rules for a
    // process that was already cached before its game became recognizable.
    detector.replace_catalog(Catalog::read(&rules).unwrap());
    let shown = detector.scan(crate::service::now_ms()).unwrap();
    assert_eq!(shown["name"], "Native Fixture");
    assert_eq!(shown["application_id"], "42");
    detector.set_executables(&[custom(name, "My custom title")]);
    let shown = detector.scan(crate::service::now_ms()).unwrap();
    assert_eq!(shown["name"], "My custom title");
    assert!(shown.get("application_id").is_none());
    detector.set_executables(&[custom(&game.to_string_lossy(), "Renamed live")]);
    assert_eq!(
        detector.scan(crate::service::now_ms()).unwrap()["name"],
        "Renamed live"
    );
    detector.set_executables(&[]);
    assert_eq!(
        detector.scan(crate::service::now_ms()).unwrap()["name"],
        "Native Fixture"
    );
    child.0.kill().unwrap();
    child.0.wait().unwrap();
    assert!(detector.scan(crate::service::now_ms()).is_some());
    assert!(detector.scan(crate::service::now_ms()).is_none());
}

#[test]
#[cfg(target_os = "linux")]
fn recognizes_a_launcher_execing_a_game_without_changing_pid() {
    use std::io::Write;
    let executable = std::env::current_exe().unwrap();
    let directory = tempfile::tempdir_in(executable.parent().unwrap()).unwrap();
    let game = directory.path().join("ib_exec_game");
    std::fs::hard_link(&executable, &game).unwrap();
    let mut child = Child(
        // exec from a single-threaded shell, as real launch scripts do.
        // proot crashes when libtest's worker thread execs a new image.
        std::process::Command::new("sh")
            .args([
                "-c",
                "read -r ready; exec \"$1\" --exact game_detection::tests::fixture_process --ignored",
                "icebreak-test-launcher",
            ])
            .arg(&game)
            .env("ICEBREAK_TEST_GAME_FIXTURE", "1")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap(),
    );
    let rules = directory.path().join("rules.json");
    std::fs::write(
        &rules,
        r#"[{"name":"Exec Game","executables":[{"os":"linux","name":"ib_exec_game"}]}]"#,
    )
    .unwrap();
    let mut detector = Detector::new(Catalog::read(&rules).unwrap(), Vec::new());
    assert!(detector.scan(crate::service::now_ms()).is_none());
    child
        .0
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"ready\n")
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(activity) = detector.scan(crate::service::now_ms()) {
            assert_eq!(activity["name"], "Exec Game");
            break;
        }
        assert!(
            Instant::now() < deadline,
            "did not refresh after exec(): child={:?}, kernel_exe={:?}, cmdline={:?}",
            child.0.try_wait(),
            std::fs::read_link(format!("/proc/{}/exe", child.0.id())),
            std::fs::read(format!("/proc/{}/cmdline", child.0.id()))
                .map(|s| String::from_utf8_lossy(&s).into_owned())
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}
