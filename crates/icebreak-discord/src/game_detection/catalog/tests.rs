use super::*;
use serde_json::json;

fn catalog(games: serde_json::Value) -> (tempfile::NamedTempFile, Catalog) {
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), serde_json::to_vec(&games).unwrap()).unwrap();
    let catalog = Catalog::read(file.path()).unwrap();
    (file, catalog)
}

#[test]
fn compact_cache_stores_in_fjall_and_preserves_old_cache_on_error() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("download.json");
    let cache = directory.path().join("games.db");
    let target = StoreTarget::Standalone(cache.clone());
    let game = json!({
        "id": "42",
        "name": "Game",
        "description": "discard this",
        "executables": [{"os": host_os(), "name": "game"}]
    });
    std::fs::write(&source, serde_json::to_vec(&[game]).unwrap()).unwrap();
    let indexed = compact(&source, Some(&target), Some("W/\"v1\"".into())).unwrap();
    assert_eq!(indexed.rule_count(), 1);
    let windows = cfg!(target_os = "windows");
    assert!(
        indexed.matches("/opt/game", &[], windows).is_some(),
        "the catalogue reads the fjall store it wrote"
    );
    assert_eq!(inspect_cache(&cache), Some((1, Some("W/\"v1\"".into()))));
    let loaded = Catalog::read(&cache).unwrap();
    assert_eq!(loaded.rule_count(), 1);
    assert!(loaded.matches("/opt/game", &[], windows).is_some());

    let replacement = json!([{
        "id": "43",
        "name": "New Game",
        "executables": [{"os": host_os(), "name": "new-game"}]
    }]);
    std::fs::write(&source, serde_json::to_vec(&replacement).unwrap()).unwrap();
    let refreshed = compact(&source, Some(&target), Some("W/\"v2\"".into())).unwrap();
    assert!(refreshed.matches("/opt/new-game", &[], windows).is_some());
    assert!(refreshed.matches("/opt/game", &[], windows).is_none());
    assert_eq!(inspect_cache(&cache), Some((1, Some("W/\"v2\"".into()))));

    let mut invalid = std::fs::read(&source).unwrap();
    invalid.extend_from_slice(b" trailing invalid data");
    std::fs::write(&source, invalid).unwrap();
    assert!(compact(&source, Some(&target), None).is_err());
    assert_eq!(inspect_cache(&cache), Some((1, Some("W/\"v2\"".into()))));

    std::fs::write(&source, b"[]").unwrap();
    assert!(compact(&source, Some(&target), None).is_err());
    assert_eq!(inspect_cache(&cache), Some((1, Some("W/\"v2\"".into()))));

    // Without a cache, the catalogue works purely in memory.
    std::fs::write(&source, serde_json::to_vec(&replacement).unwrap()).unwrap();
    let unnamed = compact(&source, None, None).unwrap();
    std::fs::remove_file(&source).unwrap();
    assert!(unnamed.matches("/opt/new-game", &[], windows).is_some());
}

#[test]
fn reads_toml_custom_game_catalogue() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("custom.toml");
    let os = host_os();
    std::fs::write(
        &path,
        format!(
            "[[games]]\nid = \"99\"\nname = \"TOML Game\"\n[[games.executables]]\nos = \"{os}\"\nname = \"toml_game\"\n"
        ),
    )
    .unwrap();
    let catalog = Catalog::read(&path).unwrap();
    assert_eq!(catalog.rule_count(), 1);
    let game = catalog
        .matches("/opt/toml_game", &[], cfg!(target_os = "windows"))
        .unwrap();
    assert_eq!(&*game.name, "TOML Game");
    assert_eq!(game.id, Some(99));
}

#[test]
fn reads_public_nullable_skus_and_discards_launchers_and_other_platforms() {
    let (file, catalog) = catalog(json!([
        {
            "id": "42",
            "name": "Verified Steam Game",
            "third_party_skus": [
                {"distributor": "battlenet", "id": null},
                {"distributor": "steam", "id": "123"}
            ],
            "executables": [{"name": "launcher", "os": host_os(), "is_launcher": true}]
        },
        {
            "id": "43",
            "name": "Game",
            "executables": [{"name": "native_game", "os": host_os()}]
        }
    ]));
    let steam = catalog.steam_games(&HashSet::from([123, 124]));
    assert_eq!(&*steam[&123].name, "Verified Steam Game");
    assert_eq!(steam[&123].id, Some(42));
    assert!(!steam.contains_key(&124));
    assert!(
        catalog
            .matches("/games/launcher", &[], cfg!(target_os = "windows"))
            .is_none()
    );
    assert!(
        catalog
            .matches("/games/native_game", &[], cfg!(target_os = "windows"))
            .is_some()
    );
    std::fs::write(file.path(), "[] trailing invalid data").unwrap();
    assert!(Catalog::read(file.path()).is_err());
}

#[test]
#[cfg(target_os = "linux")]
fn keeps_only_name_hashes_and_reads_rules_once_per_name() {
    let (_file, catalog) = catalog(json!([
        {"id":"42","name":"Game","executables":[{"os":"win32","name":"game.exe"},{"os":"linux","name":"game"}]},
        {"id":"43","name":"Other","executables":[{"os":"linux","name":"other"}]}
    ]));
    assert!(
        catalog.kept.borrow().is_empty(),
        "no rules until a name is seen"
    );
    catalog.prepare([("/opt/game", false), ("/opt/unknown", false)]);
    assert_eq!(catalog.kept.borrow().len(), 1, "only names the list has");
    assert!(catalog.matches("/opt/game", &[], false).is_some());
    assert!(catalog.matches("C:/game.exe", &[], true).is_some());
    assert_eq!(catalog.kept.borrow().len(), 2, "game.exe and game differ");
    assert!(catalog.matches("/opt/other", &[], false).is_some());
    assert_eq!(catalog.kept.borrow().len(), 3);
}

// Linux keeps Windows rules too, for Wine.
#[test]
#[cfg(target_os = "linux")]
fn matches_paths_on_component_boundaries_and_windows_case() {
    let (_file, catalog) = catalog(json!([{"id":"42","name":"Game","executables":[
        {"os":"win32","name":"Game/Game.EXE"},
        {"os":"linux","name":"game"}]}]));
    assert!(
        catalog
            .matches("C:\\Games\\GAME\\game.exe", &[], true)
            .is_some()
    );
    assert!(
        catalog
            .matches("C:/AnotherGame/game.exe", &[], true)
            .is_none()
    );
    assert!(catalog.matches("/opt/game", &[], false).is_some());
    assert!(catalog.matches("/opt/notgame", &[], false).is_none());
    assert!(catalog.match_path("/opt/GAME", &[], false).is_none());
}

#[test]
#[cfg(target_os = "macos")]
fn macos_recognizes_the_app_bundle_instead_of_the_inner_executable() {
    let (_file, catalog) = catalog(json!([{
        "id":"42", "name":"Mac Game", "executables":[{"os":"darwin", "name":"game.app"}]
    }]));
    assert_eq!(
        &*catalog
            .matches_macos("/Applications/Game.app/Contents/MacOS/Game", &[])
            .unwrap()
            .name,
        "Mac Game"
    );
    assert!(
        catalog
            .matches_macos("/Applications/OtherGame.app/Contents/MacOS/Game", &[])
            .is_none()
    );
}

#[test]
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn windows_handles_verbatim_paths_and_rules_with_multiple_arguments() {
    assert_eq!(normalize(r"\\?\C:\Games\Fixture", true), "c:/games/fixture");
    assert_eq!(normalize(r"\\?\UNC\server\Games", true), "//server/games");
    let (_file, catalog) = catalog(json!([{
        "name":"Runtime Game", "executables":[{"os":"win32", "name":"java.exe", "arguments":"--game fixture"}]
    }]));
    assert!(catalog.needs_arguments("C:/Runtime/java.exe"));
    assert!(!catalog.needs_arguments("C:/Runtime/game.exe"));
    assert!(catalog.matches("C:/Runtime/java.exe", &[], true).is_none());
    let args = ["java.exe", "--game", "fixture"].map(std::ffi::OsString::from);
    assert!(
        catalog
            .matches("C:/Runtime/java.exe", &args, true)
            .is_some()
    );
}
