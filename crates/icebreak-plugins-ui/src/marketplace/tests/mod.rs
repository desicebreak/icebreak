use super::*;

mod an_installed_plugin;

/// A WebP's header for a 128 by 128 picture, which is all a listing's icon
/// is measured by.
fn icon_bytes(side: u32) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(30);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&22u32.to_le_bytes());
    bytes.extend_from_slice(b"WEBP");
    bytes.extend_from_slice(b"VP8X");
    bytes.extend_from_slice(&10u32.to_le_bytes());
    bytes.push(0);
    bytes.extend_from_slice(&[0, 0, 0]);
    bytes.extend_from_slice(&(side - 1).to_le_bytes()[..3]);
    bytes.extend_from_slice(&(side - 1).to_le_bytes()[..3]);
    bytes
}

fn entry_text(id: &str) -> String {
    format!(
        r#"api = 1
id = "{id}"
name = "Word Filter"
version = "1.4.0"
description = "Hides words you'd rather not read."
authors = ["Ada"]
repo = "https://codeberg.org/ada/word-filter"
path = ""
rev = "051b765bb6abe4fe95d5e4f489f03ad7b137edbc"
sha256 = "{}"
category = "Chat"
tags = ["filtering"]
source = "https://codeberg.org/ada/word-filter"
license = "MIT"
icon = "icons/{id}.webp"

[permissions]
capabilities = ["messages.read"]
network = ["api.example.com"]
"#,
        "0".repeat(64)
    )
}

fn index_text(ids: &[&str]) -> String {
    let listed: Vec<String> = ids.iter().map(|id| format!("\"{id}\"")).collect();
    format!(
        "api = 1\nplugins = [{}]\ndelisted = []\n",
        listed.join(", ")
    )
}

fn registry(ids: &[&str]) -> Catalog {
    let entries: Vec<(String, String)> = ids
        .iter()
        .map(|id| (format!("{ENTRIES}/{id}.toml"), entry_text(id)))
        .collect();
    let icons: Vec<(String, Vec<u8>)> = ids
        .iter()
        .map(|id| (format!("{ICONS}/{id}.webp"), icon_bytes(ICON_SIDE)))
        .collect();
    Catalog::read(
        REGISTRY,
        &"a".repeat(40),
        &index_text(ids),
        &entries,
        &icons,
    )
    .expect("a registry Icebreak reads")
}

#[test]
fn a_registry_reads_as_listings_with_reviewed_entries_and_icons() {
    let catalog = registry(&["com.example.word-filter", "org.example.timestamps"]);
    assert_eq!(catalog.listings.len(), 2, "a row each");
    assert_eq!(catalog.listings[0].id, "com.example.word-filter");
    assert_eq!(catalog.listings[0].name, "Word Filter");
    assert_eq!(catalog.listings[0].author, "Ada");
    assert_eq!(catalog.listings[0].category, "Chat");
    assert_eq!(catalog.listings[0].reach(), "messages, 1 host");
    assert!(catalog.listings[0].reviewed, "a maintainer read it");
    // The icon is asked for by an address of our own, so a picture decodes
    // only where a row shows it.
    assert_eq!(
        catalog.listings[0].icon.as_deref(),
        Some("plugin-icon://com.example.word-filter")
    );
    assert_eq!(catalog.icon_count(), 2);
    assert!(catalog.icon(&icon_url("com.example.word-filter")).is_some());
    assert!(catalog.icon("plugin-icon://nobody").is_none());
    assert!(catalog.refused.is_empty());
    // What installs is the entry's own pin and folder.
    let entry = catalog.entry("com.example.word-filter").expect("an entry");
    assert_eq!(
        entry.url(),
        "https://codeberg.org/ada/word-filter@051b765bb6abe4fe95d5e4f489f03ad7b137edbc"
    );
}

/// `changes` is optional, one line and at most [`CHANGES_AT_MOST`]
/// characters: an entry that doesn't say has none, a longer one is cut,
/// and an update carries what the entry says.
#[test]
fn an_entry_may_say_what_a_version_changed_and_an_update_carries_it() {
    let file = "plugins/com.example.word-filter.toml";
    let old = entry_text("com.example.word-filter");
    let plain = Entry::parse(&old, file).expect("an entry without changes");
    assert_eq!(plain.changes, "");

    let with = |changes: &str| {
        old.replacen(
            "api = 1\n",
            &format!(
                "api = 1\nchanges = {}\n",
                toml::Value::String(changes.into())
            ),
            1,
        )
    };
    let says = Entry::parse(&with("\n  Hides whole phrases.\nAnd more."), file).expect("changes");
    assert_eq!(says.changes, "Hides whole phrases.", "its first line");
    let long = "x".repeat(CHANGES_AT_MOST + 50);
    let cut = Entry::parse(&with(&long), file).expect("long changes");
    assert_eq!(cut.changes.chars().count(), CHANGES_AT_MOST);
    assert!(cut.changes.ends_with('\u{2026}'));

    let installed = Installed {
        commit: "b".repeat(40),
        capabilities: vec!["messages.read".into()],
        ..Installed::default()
    };
    let update = says.update_over(&installed).expect("another commit");
    assert_eq!(update.changes, "Hides whole phrases.");
    assert_eq!(update.version, says.version);
    let same = Installed {
        commit: says.rev.to_ascii_uppercase(),
        ..Installed::default()
    };
    assert!(
        says.update_over(&same).is_none(),
        "this commit is installed"
    );
}

/// What an entry ports, and its import map, come through to the listing
/// the importer matches by; a map that can't be read loses only itself.
#[test]
fn an_entry_carries_what_it_ports_and_its_import_map() {
    let file = "plugins/com.example.word-filter.toml";
    let extra = r#"
[[ported_from]]
mod = "Vencord"
name = "WordFilter"
url = "https://example.invalid"

[[ported_from]]
mod = "oneko.js (loaded by Vencord)"
name = "oneko.js"
url = "https://example.invalid"

[[ported_from]]
mod = "Vencord"
name = ""
url = "https://example.invalid"

[import.names]
BetterDiscord = ["Censor"]

[import.settings.Vencord.words]
to = "words"
how = "list"
"#;
    let text = format!("{}{extra}", entry_text("com.example.word-filter"));
    let entry = Entry::parse(&text, file).expect("an entry");
    assert_eq!(
        entry.ported_from,
        [
            super::super::bring::Original {
                family: Some(super::super::bring::Family::Vencord),
                name: "WordFilter".into()
            },
            super::super::bring::Original {
                family: None,
                name: "oneko.js".into()
            }
        ]
    );
    let listing = entry.listing(true);
    let spec = listing.import.expect("its map");
    assert_eq!(
        spec.names_for(super::super::bring::Family::BetterDiscord)
            .collect::<Vec<_>>(),
        ["Censor"]
    );
    assert_eq!(
        spec.rules_for(super::super::bring::Family::Equicord).len(),
        1
    );

    let broken = format!(
        "{}\nimport = [\"not a map\"]\n",
        entry_text("com.example.word-filter")
    );
    let entry = Entry::parse(&broken, file).expect("still listed");
    assert!(entry.import.is_none());
}

/// An entry says whether it is a plugin or a theme. One that doesn't is a
/// plugin, as every entry was before themes were listed.
#[test]
fn an_entry_is_a_plugin_unless_it_says_it_is_a_theme() {
    let file = "plugins/com.example.word-filter.toml";
    let old = entry_text("com.example.word-filter");
    let entry = Entry::parse(&old, file).expect("an entry without a kind");
    assert_eq!(entry.kind, Kind::Plugin);
    assert_eq!(entry.listing(true).kind, Kind::Plugin);

    let with = |kind: &str| old.replacen("api = 1\n", &format!("api = 1\nkind = \"{kind}\"\n"), 1);
    let plugin = Entry::parse(&with("plugin"), file).expect("a plugin entry");
    assert_eq!(plugin.kind, Kind::Plugin);

    // A theme has no code, so it asks for nothing.
    assert_eq!(
        Entry::parse(&with("theme"), file),
        Err(Refusal::ThemePermissions)
    );
    let theme = with("theme")
        .replace("capabilities = [\"messages.read\"]\n", "")
        .replace("network = [\"api.example.com\"]\n", "");
    let theme = Entry::parse(&theme, file).expect("a theme entry");
    assert_eq!(theme.kind, Kind::Theme);
    assert_eq!(theme.listing(true).kind, Kind::Theme);

    // A kind from a later Icebreak is one row this one doesn't offer.
    assert_eq!(
        Entry::parse(&with("sound-pack"), file),
        Err(Refusal::Kind("sound-pack".into()))
    );
}

/// A registry that lists a plugin whose entry is broken lists the others:
/// one bad entry is a bad entry, not a bad marketplace.
#[test]
fn a_broken_entry_is_refused_and_the_rest_are_listed() {
    let entries = vec![
        (
            format!("{ENTRIES}/com.example.word-filter.toml"),
            entry_text("com.example.word-filter"),
        ),
        (
            format!("{ENTRIES}/com.example.broken.toml"),
            entry_text("com.example.broken").replace("\"MIT\"", "\"WTFPL\""),
        ),
    ];
    let icons = vec![(
        format!("{ICONS}/com.example.word-filter.webp"),
        icon_bytes(ICON_SIDE),
    )];
    let catalog = Catalog::read(
        REGISTRY,
        &"a".repeat(40),
        &index_text(&["com.example.word-filter", "com.example.broken"]),
        &entries,
        &icons,
    )
    .expect("a registry");
    assert_eq!(catalog.listings.len(), 1);
    assert_eq!(catalog.refused.len(), 1);
    assert!(
        catalog.refused[0].contains("OSI-approved"),
        "{:?}",
        catalog.refused
    );
}

/// A listing needs a license and a source link, and the source must be the
/// code review read.
#[test]
fn an_entry_without_a_license_or_a_source_is_refused() {
    let file = format!("{ENTRIES}/com.example.word-filter.toml");
    let text = entry_text("com.example.word-filter");

    let unlicensed = text.replace("license = \"MIT\"\n", "");
    assert_eq!(
        Entry::parse(&unlicensed, &file),
        Err(Refusal::License(String::new()))
    );
    assert!(
        Refusal::License(String::new())
            .text()
            .contains("OSI-approved")
    );

    let unlinked = text.replace("source = \"https://codeberg.org/ada/word-filter\"\n", "");
    assert_eq!(
        Entry::parse(&unlinked, &file),
        Err(Refusal::Source(String::new()))
    );
    assert!(
        Refusal::Source(String::new())
            .text()
            .contains("review reads the source")
    );

    // A link to someone else's repository isn't the code that was listed.
    let elsewhere = text.replace(
        "source = \"https://codeberg.org/ada/word-filter\"",
        "source = \"https://codeberg.org/someone/other\"",
    );
    assert!(matches!(
        Entry::parse(&elsewhere, &file),
        Err(Refusal::Source(_))
    ));
}

/// A bare `*` is every host there is, which is what a capability is for.
#[test]
fn a_bare_star_host_is_refused() {
    let file = format!("{ENTRIES}/com.example.word-filter.toml");
    let text = entry_text("com.example.word-filter")
        .replace("network = [\"api.example.com\"]", "network = [\"*\"]");
    assert_eq!(Entry::parse(&text, &file), Err(Refusal::Host("*".into())));
    assert!(Refusal::Host("*".into()).text().contains("bare `*`"));
    // A wildcard below a domain is a host pattern, and is allowed.
    let allowed = entry_text("com.example.word-filter").replace(
        "network = [\"api.example.com\"]",
        "network = [\"*.example.com\"]",
    );
    assert!(Entry::parse(&allowed, &file).is_ok());
}

/// An entry pins a commit and a hash; a branch, or a hash of another shape,
/// leaves nothing to check an install against.
#[test]
fn an_entry_pins_a_commit_and_a_hash() {
    let file = format!("{ENTRIES}/com.example.word-filter.toml");
    let text = entry_text("com.example.word-filter");
    let branch = text.replace("051b765bb6abe4fe95d5e4f489f03ad7b137edbc", "main");
    assert!(matches!(Entry::parse(&branch, &file), Err(Refusal::Rev(_))));
    let short = text.replace("051b765bb6abe4fe95d5e4f489f03ad7b137edbc", "051b765b");
    assert!(matches!(Entry::parse(&short, &file), Err(Refusal::Rev(_))));
    let hash = text.replace(&"0".repeat(64), "not a hash");
    assert!(matches!(
        Entry::parse(&hash, &file),
        Err(Refusal::Sha256(_))
    ));
}

/// What an install fetched is checked against the entry: the commit the
/// registry pinned, and the hash of the module that runs. Either one
/// changed is refused, because the review read the other.
#[test]
fn a_tampered_commit_or_hash_is_refused() {
    let catalog = registry(&["com.example.word-filter"]);
    let entry = catalog.entry("com.example.word-filter").expect("an entry");
    let module = b"icebreak.register({});".to_vec();
    let honest = Fetched {
        id: PluginId::parse("com.example.word-filter").expect("an id"),
        source: entry.repo.clone(),
        path: entry.path.clone(),
        reference: entry.rev.clone(),
        rev: entry.rev.clone(),
        manifest: "api = 1\nid = \"com.example.word-filter\"\nname = \"Word Filter\"\nversion = \"1.4.0\"\n"
            .into(),
        module: Some(module.clone()),
        icon: None,
        assets: Vec::new(),
    };
    // The registry's hash is of another module.
    let error = catalog.verify(entry, &honest).expect_err("not that module");
    assert!(
        error.contains("isn't the one its repository holds"),
        "{error}"
    );
    assert!(error.contains("nothing was installed"), "{error}");

    // A repository that moved under its pin.
    let moved = Fetched {
        rev: "b".repeat(40),
        ..honest.clone()
    };
    let error = catalog.verify(entry, &moved).expect_err("not that commit");
    assert!(error.contains("pinned to commit"), "{error}");

    // The entry that pins what the repository holds is accepted.
    let pinned = Entry {
        sha256: icebreak_plugins_store::store::sha256(&module),
        ..entry.clone()
    };
    assert!(catalog.verify(&pinned, &honest).is_ok());
}
