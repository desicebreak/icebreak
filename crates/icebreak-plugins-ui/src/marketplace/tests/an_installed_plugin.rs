use super::*;

/// An installed plugin whose pin is behind the registry's has an update,
/// and one that would gain a capability says so: that one needs consent
/// again, and the others are one click.
#[test]
pub(super) fn an_installed_plugin_behind_the_registry_has_an_update() {
    let catalog = registry(&["com.example.word-filter"]);
    let entry = catalog.entry("com.example.word-filter").expect("an entry");
    let mut installed = Installed {
        id: entry.id.clone(),
        name: "Word Filter".into(),
        version: "1.3.0".into(),
        origin: Origin::Url,
        source: entry.repo.clone(),
        path: entry.path.clone(),
        commit: "c".repeat(40),
        capabilities: Vec::new(),
        ..Installed::default()
    };
    catalog.describe(std::slice::from_mut(&mut installed));
    assert_eq!(
        installed.origin,
        Origin::Marketplace,
        "the registry lists it"
    );
    let update = installed.update.clone().expect("an update");
    assert_eq!(update.version, "1.4.0");
    assert_eq!(update.adds, ["messages.read"], "it asks for more now");

    // At the pinned commit there is nothing to do.
    installed.commit = entry.rev.clone();
    catalog.describe(std::slice::from_mut(&mut installed));
    assert!(installed.update.is_none());

    // A plugin from a URL nobody lists keeps its origin and has no update.
    let mut stranger = Installed {
        id: "org.example.stranger".into(),
        source: "https://github.com/bea/translate".into(),
        commit: "d".repeat(40),
        ..Installed::default()
    };
    catalog.describe(std::slice::from_mut(&mut stranger));
    assert_eq!(stranger.origin, Origin::Url);
    assert!(stranger.update.is_none());
}

#[test]
pub(super) fn local_marketplace_entries_use_the_file_fetchers_ref_syntax() {
    let entry = Entry {
        repo: "file:///tmp/plugins".into(),
        rev: "a".repeat(40),
        path: "ping".into(),
        ..Entry::default()
    };
    assert_eq!(
        entry.url(),
        format!("file:///tmp/plugins#ref={}&path=ping", entry.rev)
    );
}

#[test]
pub(super) fn a_new_pin_can_change_the_manifest_or_assets_without_a_version_bump() {
    let catalog = registry(&["com.example.word-filter"]);
    let entry = catalog.entry("com.example.word-filter").unwrap();
    let mut installed = Installed {
        id: entry.id.clone(),
        version: entry.version.clone(),
        source: entry.repo.clone(),
        path: entry.path.clone(),
        commit: "c".repeat(40),
        reference: "stable".into(),
        ..Installed::default()
    };
    catalog.describe(std::slice::from_mut(&mut installed));
    assert_eq!(installed.origin, Origin::Url);
    assert!(installed.update.is_none());
    installed.reference = installed.commit.clone();
    catalog.describe(std::slice::from_mut(&mut installed));
    assert!(installed.update.is_some());
    assert_eq!(installed.commit, "c".repeat(40));
    installed.version = "1.5.0".into();
    assert!(entry.update_over(&installed).is_none());
}

/// A plugin taken down for a security reason is a notice for whoever has
/// it, and one merely delisted is not.
#[test]
pub(super) fn a_security_delisting_warns_only_those_who_have_it() {
    let index = r#"api = 1
plugins = ["com.example.word-filter"]

[[delisted]]
id = "org.example.leaky"
reason = "it sent your token to a server"
security = true

[[delisted]]
id = "org.example.abandoned"
security = false
"#;
    let catalog = Catalog::read(
        REGISTRY,
        &"a".repeat(40),
        index,
        &[(
            format!("{ENTRIES}/com.example.word-filter.toml"),
            entry_text("com.example.word-filter"),
        )],
        &[],
    )
    .expect("a registry");
    let leaky = Installed {
        id: "org.example.leaky".into(),
        name: "Leaky".into(),
        ..Installed::default()
    };
    let warnings = catalog.warnings(&[leaky]);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("Leaky"), "{warnings:?}");
    assert!(warnings[0].contains("sent your token"), "{warnings:?}");
    assert!(
        warnings[0].contains("Remove it"),
        "it offers removal: {warnings:?}"
    );
    // Nobody has the abandoned one, and the abandoned one isn't security.
    assert!(catalog.warnings(&[]).is_empty());
    assert!(
        catalog
            .warnings(&[Installed {
                id: "org.example.abandoned".into(),
                ..Installed::default()
            }])
            .is_empty()
    );
}

/// An icon is the registry's own, 128 by 128, at most 24 KiB: anything else
/// is refused rather than drawn.
#[test]
pub(super) fn an_icon_that_is_not_the_registrys_own_is_refused() {
    assert_eq!(webp_size(&icon_bytes(128)), Some((128, 128)));
    assert_eq!(check_icon("icons/a.webp", &icon_bytes(128)), Ok(()));
    assert!(check_icon("icons/a.webp", &icon_bytes(64)).is_err());
    assert!(check_icon("icons/a.webp", b"\x89PNG\r\n\x1a\n").is_err());
    let too_big = vec![0; ICON_BYTES + 1];
    assert!(check_icon("icons/a.webp", &too_big).is_err());

    // An entry's icon has to be the one file the registry would hold for it.
    let file = format!("{ENTRIES}/com.example.word-filter.toml");
    let elsewhere = entry_text("com.example.word-filter").replace(
        "icons/com.example.word-filter.webp",
        "https://example.com/icon.webp",
    );
    assert!(matches!(
        Entry::parse(&elsewhere, &file),
        Err(Refusal::Icon(_))
    ));
}

#[test]
pub(super) fn an_index_lists_each_plugin_once_and_speaks_this_api() {
    assert_eq!(
        Index::parse("api = 2\nplugins = [\"a.b\"]\n"),
        Err(Refusal::Api(Some(2)))
    );
    assert_eq!(
        Index::parse("api = 1\nplugins = []\n"),
        Ok(Index::default())
    );
    assert!(Index::parse("api = 1\n").is_err());
    assert_eq!(
        Index::parse("api = 1\nplugins = [\"com.example.a\", \"com.example.a\"]\n"),
        Err(Refusal::Duplicate("com.example.a".into()))
    );
    assert_eq!(
        Index::parse("api = 1\nplugins = [\"not an id\"]\n"),
        Err(Refusal::Id("not an id".into()))
    );
    assert!(Index::parse("api = 1\nplugins = [\"com.example.a\"]\n").is_ok());
}

/// A license expression is OSI-approved only if every license in it is.
#[test]
pub(super) fn only_osi_approved_licenses_are_listed() {
    assert!(osi_approved("MIT"));
    assert!(osi_approved("Apache-2.0"));
    assert!(osi_approved("GPL-3.0-or-later"));
    assert!(osi_approved("LGPL-2.1-only"));
    assert!(osi_approved("MIT OR Apache-2.0"));
    assert!(!osi_approved(""));
    assert!(!osi_approved("WTFPL"));
    assert!(!osi_approved("MIT OR WTFPL"));
    assert!(!osi_approved("Proprietary"));
}

#[test]
pub(super) fn a_repository_and_its_folder_are_what_a_listing_installs() {
    let file = format!("{ENTRIES}/com.example.word-filter.toml");
    let in_a_monorepo = entry_text("com.example.word-filter")
        .replace("path = \"\"", "path = \"plugins/word-filter\"")
        .replace(
            "source = \"https://codeberg.org/ada/word-filter\"",
            "source = \"https://codeberg.org/ada/word-filter#path=plugins/word-filter\"",
        );
    let entry = Entry::parse(&in_a_monorepo, &file).expect("a folder inside a repository");
    assert_eq!(entry.path, "plugins/word-filter");
    assert_eq!(
        entry.url(),
        format!(
            "https://codeberg.org/ada/word-filter@{}#path=plugins/word-filter",
            entry.rev
        )
    );

    let climbing =
        entry_text("com.example.word-filter").replace("path = \"\"", "path = \"../elsewhere\"");
    assert!(matches!(
        Entry::parse(&climbing, &file),
        Err(Refusal::Path(_))
    ));
}
