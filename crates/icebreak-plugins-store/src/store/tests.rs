use super::*;

fn store() -> (tempfile::TempDir, Store) {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let store = Store::open(directory.path()).expect("a store");
    (directory, store)
}

fn id(text: &str) -> PluginId {
    PluginId::parse(text).expect("a plugin id")
}

fn package(id_text: &str, version: &str, module: &[u8]) -> Package {
    Package {
        id: id(id_text),
        source: "https://codeberg.org/ada/word-filter".to_owned(),
        path: String::new(),
        reference: "main".to_owned(),
        rev: version.to_owned(),
        manifest: format!(
            "api = 1\nid = \"{id_text}\"\nname = \"M\"\nversion = \"{version}\"\nentry = \"plugin.js\"\n"
        ),
        module: module.to_vec(),
        icon: None,
        assets: Vec::new(),
    }
}

/// The version directories in the store, sorted, so a test can count them.
fn versions(store: &Store) -> Vec<String> {
    let Ok(entries) = fs::read_dir(store.root().join(STORE)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The lock entry for one plugin, read from the file as `page` would.
fn entry(store: &Store, plugin: &PluginId) -> LockEntry {
    store
        .lock()
        .expect("the lock file")
        .plugins
        .remove(plugin)
        .expect("its entry")
}

/// What the lock file costs on the interface thread with a catalog's worth
/// installed: an install, a switch and an uninstall each rewrite
/// `lock.toml` whole, and the thread that asked waits for the write. A
/// measurement rather than a check, so it is ignored by default:
///
/// ```sh
/// cargo test -p icebreak-plugins store::tests::perf_lock_file_with_two_hundred_plugins -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement; run with --ignored --nocapture"]
fn perf_lock_file_with_two_hundred_plugins() {
    let (_directory, mut store) = store();
    let module = vec![0x5a_u8; 64 << 10];
    let started = std::time::Instant::now();
    for index in 0..200 {
        let package = package(&format!("com.example.plugin-{index:03}"), "1.0.0", &module);
        store.install(&package).expect("it installs");
    }
    let installs = started.elapsed();
    let lock = fs::metadata(store.lock_path()).map_or(0, |meta| meta.len());
    type Step = Box<dyn FnMut(&mut Store, u32)>;
    let mut time = |what: &str, rounds: u32, mut step: Step| {
        let started = std::time::Instant::now();
        for round in 0..rounds {
            step(&mut store, round);
        }
        let each = started.elapsed() / rounds;
        println!("{what:<44} {:>8.2} ms each", each.as_secs_f64() * 1000.0);
    };
    println!(
        "200 installs: {:.0} ms total, {:.2} ms each; lock.toml is {} KiB",
        installs.as_secs_f64() * 1000.0,
        installs.as_secs_f64() * 1000.0 / 200.0,
        lock >> 10
    );
    time(
        "set_enabled with 200 installed",
        20,
        Box::new(|store, round| {
            let plugin = id(&format!("com.example.plugin-{:03}", round % 200));
            store
                .set_enabled(&plugin, round % 2 == 0)
                .expect("switched");
        }),
    );
    let updated = module;
    time(
        "install (an update) with 200 installed",
        10,
        Box::new(move |store, round| {
            let package = package(
                &format!("com.example.plugin-{:03}", round % 200),
                &format!("1.0.{}", round + 1),
                &updated,
            );
            store.install(&package).expect("it installs");
        }),
    );
    time(
        "read the lock with 200 installed",
        20,
        Box::new(|store, _| {
            std::hint::black_box(store.lock().expect("the lock file"));
        }),
    );
    time(
        "uninstall with 200 installed",
        10,
        Box::new(|store, round| {
            let plugin = id(&format!("com.example.plugin-{:03}", 190 + round));
            store.uninstall(&plugin, true).expect("gone");
        }),
    );
}

/// A module is stored at the name its manifest uses, because that is the
/// name the registry reads it back by: a plugin installed from `Ping.js`
/// declares `ping.js`, and writing `plugin.js` left it installed and
/// unable to run.
#[test]
fn a_module_keeps_the_name_its_manifest_gives_it() {
    let (_directory, mut store) = store();
    let mut package = package("local.ping", "0.1.0", b"icebreak.register({});");
    package.manifest = package.manifest.replace("\"plugin.js\"", "\"ping.js\"");
    store.install(&package).expect("it installs");

    let entry = entry(&store, &package.id);
    let directory = store.root().join(STORE).join(&entry.store);
    assert!(
        directory.join("ping.js").is_file(),
        "{:?}",
        versions(&store)
    );
    assert!(!directory.join("plugin.js").exists());
    // And what the registry reads is there, which is what enabling needs.
    let module = store.module(&entry, &store.manifest(&entry).expect("its manifest"));
    assert!(module.is_ok(), "{module:?}");
}

/// A version a build wrote with the wrong file names is rewritten rather
/// than kept: installing the same `.js` again is how a person fixes the
/// plugin that kept crashing, and the bytes are the same either way.
#[test]
fn installing_again_repairs_a_version_missing_its_named_module() {
    let (_directory, mut store) = store();
    let mut package = package("local.ping", "0.1.0", b"icebreak.register({});");
    package.manifest = package.manifest.replace("\"plugin.js\"", "\"ping.js\"");
    store.install(&package).expect("it installs");
    let entry = entry(&store, &package.id);
    let directory = store.root().join(STORE).join(&entry.store);
    // What the build that named every module `plugin.js` left behind.
    fs::remove_file(directory.join("ping.js")).expect("its module");
    fs::write(directory.join("plugin.js"), b"icebreak.register({});").expect("the old name");

    store.install(&package).expect("it installs again");
    assert!(directory.join("ping.js").is_file(), "named again");
    assert!(
        store
            .module(&entry, &store.manifest(&entry).expect("its manifest"))
            .is_ok(),
        "and the registry can read it"
    );
}

#[test]
fn an_install_writes_its_files_under_one_content_addressed_name() {
    let (_directory, mut store) = store();
    let mut package = package("com.example.install", "1.0.0", b"icebreak.register({});");
    package.icon = Some(b"png".to_vec());
    store.install(&package).expect("it installs");

    // The name covers the module and the manifest together: a manifest that
    // changed with the module unchanged must not share a directory.
    let address = entry(&store, &package.id).store;
    let digest = hex(&Sha256::digest(&package.module));
    assert_ne!(address, digest, "the manifest is part of the name");
    let directory = store.root().join(STORE).join(&address);
    assert_eq!(
        fs::read(directory.join("plugin.js")).expect("the module"),
        package.module
    );
    assert_eq!(
        fs::read_to_string(directory.join(MANIFEST_FILE)).expect("the manifest"),
        package.manifest
    );
    assert_eq!(
        fs::read(directory.join("icon.png")).expect("the icon"),
        b"png"
    );
    // One directory, whole: no temporary one is left behind.
    assert_eq!(versions(&store), vec![address.clone()]);

    let installed = entry(&store, &package.id);
    assert_eq!(installed.source, package.source);
    assert_eq!(installed.path, "");
    assert_eq!(installed.reference, "main");
    assert_eq!(installed.rev, "1.0.0");
    assert_eq!(installed.store, address);
    assert_eq!(installed.module_sha256, digest);
    assert_eq!(
        installed.manifest_sha256,
        hex(&Sha256::digest(package.manifest.as_bytes()))
    );
    assert!(!installed.enabled, "a new plugin starts off");
    assert!(installed.previous.is_none());

    let text = fs::read_to_string(store.root().join(LOCK)).expect("the lock file");
    assert!(text.contains("origin = \"url\""), "{text}");
}

#[test]
fn an_update_keeps_one_version_to_roll_back_to() {
    let (_directory, mut store) = store();
    let plugin = id("com.example.roll");
    let first = package("com.example.roll", "1.0.0", b"module one");
    store.install(&first).expect("it installs");
    store.set_enabled(&plugin, true).expect("it is on");
    // What the person set sits in its data folder, which an update leaves.
    let settings = store.settings_path(&plugin);
    fs::create_dir_all(settings.parent().expect("its folder")).expect("the data folder");
    fs::write(&settings, "shortest = 3\n").expect("a setting");
    store
        .install(&package("com.example.roll", "2.0.0", b"module two"))
        .expect("it updates");

    let updated = entry(&store, &plugin);
    assert!(
        updated.enabled,
        "the person's choice of on survives an update"
    );
    assert_eq!(
        fs::read_to_string(&settings).expect("the settings are still there"),
        "shortest = 3\n",
        "and so do the person's settings"
    );
    assert_eq!(
        updated.previous.as_ref().expect("the version before").rev,
        "1.0.0"
    );

    store
        .install(&package("com.example.roll", "3.0.0", b"module three"))
        .expect("it updates again");
    let entry_three = entry(&store, &plugin);
    assert_eq!(entry_three.rev, "3.0.0");
    assert_eq!(
        entry_three
            .previous
            .as_ref()
            .expect("the version before")
            .rev,
        "2.0.0"
    );
    // Current and previous, and nothing older.
    assert_eq!(versions(&store).len(), 2, "{:?}", versions(&store));

    store.roll_back(&plugin).expect("it rolls back");
    let rolled = entry(&store, &plugin);
    assert_eq!(rolled.rev, "2.0.0");
    assert_eq!(
        rolled
            .previous
            .as_ref()
            .expect("the version it replaced")
            .rev,
        "3.0.0"
    );
    // The entry names files that are still there, and the module is checked
    // against its digest as it is on every load.
    let manifest = store.manifest(&rolled).expect("its manifest");
    let module = store.module(&rolled, &manifest).expect("its module");
    assert_eq!(fs::read(&module.path).expect("the module"), b"module two");

    // A roll back is undone by rolling back again.
    store.roll_back(&plugin).expect("it rolls forward again");
    assert_eq!(entry(&store, &plugin).rev, "3.0.0");
    assert_eq!(versions(&store).len(), 2, "{:?}", versions(&store));
}

#[test]
fn a_roll_back_with_nothing_before_it_is_refused() {
    let (_directory, mut store) = store();
    let package = package("com.example.only", "1.0.0", b"module one");
    store.install(&package).expect("it installs");
    let error = store
        .roll_back(&package.id)
        .expect_err("there is nothing before it");
    assert!(error.to_string().contains("no previous version"), "{error}");
}

#[test]
fn one_id_from_two_folders_is_refused() {
    let (_directory, mut store) = store();
    let first = package("com.example.monorepo", "1.0.0", b"module one");
    store.install(&first).expect("it installs");

    let mut copied = package("com.example.monorepo", "1.0.0", b"module one");
    copied.path = "plugins/copied".to_owned();
    let error = store.install(&copied).expect_err("two folders, one id");
    assert_eq!(
        error.to_string(),
        "another plugin already uses com.example.monorepo"
    );

    // The same folder under the same source is an update, not a second
    // plugin.
    store.install(&first).expect("it updates");
}

#[test]
fn uninstalling_removes_its_files_and_its_data_only_when_asked() {
    let (_directory, mut store) = store();
    let plugin = id("com.example.remove");
    store
        .install(&package("com.example.remove", "1.0.0", b"module one"))
        .expect("it installs");
    store
        .install(&package("com.example.remove", "2.0.0", b"module two"))
        .expect("it updates");
    store
        .storage_set(&plugin, "seen", serde_json::json!(1), 4096)
        .expect("it fits");
    store.flush();
    let data = store.data_dir(&plugin);
    fs::create_dir_all(&data).expect("a data folder");
    fs::write(store.settings_path(&plugin), "mode = \"hide\"\n").expect("settings");
    assert!(
        store
            .kv(false)
            .expect("kv")
            .expect("open")
            .has_plugin(&plugin)
    );

    store.uninstall(&plugin, false).expect("it uninstalls");
    assert!(versions(&store).is_empty(), "{:?}", versions(&store));
    assert!(store.lock().expect("the lock file").plugins.is_empty());
    assert!(
        store
            .kv(false)
            .expect("kv")
            .expect("open")
            .has_plugin(&plugin),
        "storage and settings stay unless they are asked for"
    );
    assert!(store.settings_path(&plugin).is_file());

    store
        .install(&package("com.example.remove", "1.0.0", b"module one"))
        .expect("it installs again");
    let error = store
        .uninstall(&id("com.example.never"), true)
        .expect_err("it was never installed");
    assert!(error.to_string().contains("isn't installed"), "{error}");

    store.uninstall(&plugin, true).expect("it uninstalls");
    assert!(!data.is_dir(), "its settings go with it");
    assert!(
        !store
            .kv(false)
            .expect("kv")
            .expect("open")
            .has_plugin(&plugin),
        "its storage goes with it"
    );
    assert!(versions(&store).is_empty(), "{:?}", versions(&store));
}

#[test]
fn a_failed_lock_write_leaves_no_version_behind() {
    let (directory, mut store) = store();
    let root = directory.path().join("plugins");
    // A directory where `write_atomically` writes its temporary file: the
    // version's files are written, then the lock file can't be.
    fs::create_dir_all(root.join("lock.tmp")).expect("an obstruction");
    let package = package("com.example.fail", "1.0.0", b"module one");
    store
        .install(&package)
        .expect_err("the lock can't be written");
    assert!(versions(&store).is_empty(), "{:?}", versions(&store));
    assert!(!root.join(LOCK).exists());
}

#[test]
fn a_hex_digest_is_lowercase_and_padded() {
    assert_eq!(hex(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
}

#[test]
fn storage_survives_a_flush_and_a_new_store() {
    let (directory, mut store) = store();
    let plugin = id("com.example.store");
    store
        .storage_set(&plugin, "seen", serde_json::json!(3), 4096)
        .expect("it fits");
    store.flush();
    assert!(store.root().join(crate::kv::DB_DIR).is_dir());

    let mut reopened = Store::open(directory.path()).expect("the store again");
    assert_eq!(
        reopened.storage_get(&plugin, "seen"),
        Some(serde_json::json!(3))
    );
    assert_eq!(
        reopened.storage_list(&plugin, "se"),
        vec!["seen".to_owned()]
    );
}

#[test]
fn a_write_past_the_cap_is_refused_and_changes_nothing() {
    let (_directory, mut store) = store();
    let plugin = id("com.example.cap");
    store
        .storage_set(&plugin, "k", serde_json::json!("x".repeat(64)), 128)
        .expect("it fits");
    let error = store
        .storage_set(&plugin, "k2", serde_json::json!("y".repeat(128)), 128)
        .expect_err("it can't fit");
    assert!(error.contains("128 bytes"), "{error}");
    assert_eq!(store.storage_get(&plugin, "k2"), None);
}

#[test]
fn deleting_a_key_frees_its_bytes() {
    let (_directory, mut store) = store();
    let plugin = id("com.example.delete");
    store
        .storage_set(&plugin, "a", serde_json::json!("x".repeat(60)), 128)
        .expect("it fits");
    store.storage_delete(&plugin, "a").expect("it deletes");
    store
        .storage_set(&plugin, "b", serde_json::json!("y".repeat(100)), 128)
        .expect("the room is free again");
}

#[test]
fn clearing_forgets_every_key_and_frees_the_quota() {
    let (_directory, mut store) = store();
    let plugin = id("com.example.clear");
    for key in ["a", "b"] {
        store
            .storage_set(&plugin, key, serde_json::json!("x".repeat(50)), 128)
            .expect("it fits");
    }
    store.storage_clear(&plugin);
    assert!(store.storage_list(&plugin, "").is_empty());
    store
        .storage_set(&plugin, "c", serde_json::json!("y".repeat(100)), 128)
        .expect("the whole quota is free again");
}

#[test]
fn a_toggle_leaves_the_rest_of_the_lock_file_alone() {
    let (directory, store) = store();
    let root = directory.path().join("plugins");
    fs::create_dir_all(&root).expect("the plugin directory");
    fs::write(
        root.join(LOCK),
        "version = 1\n\n[plugins.\"com.example.lock\"]\nrev = \"abc\"\norigin = \"url\"\nenabled = false\n",
    )
    .expect("a lock file");
    store
        .set_enabled(&id("com.example.lock"), true)
        .expect("it toggles");
    let text = fs::read_to_string(root.join(LOCK)).expect("the lock file");
    assert!(text.contains("enabled = true"), "{text}");
    assert!(text.contains("origin = \"url\""), "{text}");
}

#[test]
fn a_module_is_refused_when_its_digest_does_not_match() {
    let (directory, store) = store();
    let directory = directory.path().join("plugins").join(STORE).join("aa");
    fs::create_dir_all(&directory).expect("a store directory");
    fs::write(directory.join(MANIFEST_FILE), "").expect("a manifest");
    fs::write(directory.join("plugin.js"), b"not the module").expect("a module");
    let entry = LockEntry {
        module_sha256: "aa".to_owned(),
        ..LockEntry::default()
    };
    let manifest = PluginManifest::parse(
        "api = 1\nid = \"com.example.module\"\nname = \"M\"\nversion = \"1.0.0\"\nentry = \"plugin.js\"\n",
    )
    .expect("a manifest");
    let error = store.module(&entry, &manifest).expect_err("a mismatch");
    assert!(
        error.contains("isn't the one that was installed"),
        "{error}"
    );
}

#[test]
fn assets_are_stored_by_name_and_checked_again_when_read() {
    let (_directory, mut store) = store();
    let mut with_assets = package("dev.local.sounds", "1.0.0", b"icebreak.register({});");
    with_assets.manifest = "api = 1\nid = \"dev.local.sounds\"\nname = \"Sounds\"\nversion = \"1.0.0\"\nentry = \"plugin.js\"\n\n[assets]\nbeep = \"sounds/beep.wav\"\nlogo = \"logo.png\"\n".to_owned();
    with_assets.assets = vec![
        ("beep".to_owned(), b"RIFF\0\0\0\0WAVEfmt ".to_vec()),
        ("logo".to_owned(), b"\x89PNG\r\n\x1a\nIHDR".to_vec()),
    ];
    store.install(&with_assets).expect("it installs");
    let lock = store.lock().expect("a lock file");
    let entry = lock
        .plugins
        .get(&id("dev.local.sounds"))
        .expect("its entry");
    assert!(!entry.assets_sha256.is_empty(), "the assets have a digest");
    let manifest = store.manifest(entry).expect("its manifest");
    let infos = store.asset_infos(entry, &manifest);
    assert_eq!(infos.len(), 2);
    let (kind, bytes) = store.asset(entry, &manifest, "beep").expect("the sound");
    assert_eq!(kind, icebreak_plugin_api::assets::AssetKind::Wav);
    assert_eq!(bytes, b"RIFF\0\0\0\0WAVEfmt ");
    assert!(
        store.asset(entry, &manifest, "../lock.toml").is_err(),
        "a name is a key, never a path"
    );
    assert!(store.asset(entry, &manifest, "other").is_err());
    // A file changed on disk after the install is checked as it is read.
    let directory = store.store_dir(entry).expect("its directory");
    fs::write(directory.join(ASSETS).join("logo"), b"<svg/>").expect("a write");
    assert!(store.asset(entry, &manifest, "logo").is_err());
    // The same module and manifest with other assets is another version.
    let mut changed = package("dev.local.sounds", "1.0.0", b"icebreak.register({});");
    changed.manifest = with_assets.manifest.clone();
    changed.assets = vec![
        ("beep".to_owned(), b"OggS\0".to_vec()),
        ("logo".to_owned(), b"\x89PNG\r\n\x1a\nIHDR".to_vec()),
    ];
    store.install(&changed).expect("it installs");
    let lock = store.lock().expect("a lock file");
    let updated = lock
        .plugins
        .get(&id("dev.local.sounds"))
        .expect("its entry");
    assert_ne!(updated.store, entry.store, "new assets are a new address");
}
