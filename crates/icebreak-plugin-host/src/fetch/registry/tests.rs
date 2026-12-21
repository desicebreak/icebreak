use super::*;

fn entry_text(id: &str) -> String {
    format!(
        r#"api = 1
id = "{id}"
name = "Word Filter"
version = "1.4.0"
description = "Hides words."
authors = ["Ada"]
repo = "https://codeberg.org/ada/word-filter"
path = ""
rev = "{}"
sha256 = "{}"
category = "Chat"
tags = []
source = "https://codeberg.org/ada/word-filter"
license = "MIT"
icon = "icons/{id}.webp"

[permissions]
capabilities = ["messages.read"]
network = ["api.example.com"]
"#,
        "a".repeat(40),
        "0".repeat(64)
    )
}

#[test]
fn an_entry_is_checked_for_what_a_listing_promises() {
    let file = "plugins/com.example.word-filter.toml";
    assert!(Entry::parse(&entry_text("com.example.word-filter"), file).is_ok());

    // A license a listing may not carry.
    let unlicensed = entry_text("com.example.word-filter").replace("\"MIT\"", "\"WTFPL\"");
    let error = Entry::parse(&unlicensed, file).expect_err("not OSI-approved");
    assert!(error.to_string().contains("OSI-approved"), "{error}");

    // A source link review didn't read.
    let elsewhere = entry_text("com.example.word-filter").replace(
        "source = \"https://codeberg.org/ada/word-filter\"",
        "source = \"https://example.net/other\"",
    );
    let error = Entry::parse(&elsewhere, file).expect_err("not that repository");
    assert!(error.to_string().contains("review read"), "{error}");

    // A bare `*` is every host there is.
    let every = entry_text("com.example.word-filter")
        .replace("network = [\"api.example.com\"]", "network = [\"*\"]");
    let error = Entry::parse(&every, file).expect_err("a bare `*` is refused");
    assert!(error.to_string().contains("bare `*`"), "{error}");

    // A branch instead of a commit.
    let branch = entry_text("com.example.word-filter").replace(&"a".repeat(40), "main");
    let error = Entry::parse(&branch, file).expect_err("not a commit");
    assert!(error.to_string().contains("40-character"), "{error}");
}

/// A listing may name a repository on the network and nowhere else. A
/// `file://` one is read by running git's own `upload-pack` against it, and
/// a repository whose config sets `uploadpack.packObjectsHook` makes that a
/// program of the repository's choosing.
#[test]
fn an_entry_may_not_name_a_file_url() {
    let file = "plugins/com.example.word-filter.toml";
    let local = entry_text("com.example.word-filter")
        .replace(
            "repo = \"https://codeberg.org/ada/word-filter\"",
            "repo = \"file:///home/you/word-filter\"",
        )
        .replace(
            "source = \"https://codeberg.org/ada/word-filter\"",
            "source = \"file:///home/you/word-filter\"",
        );
    let error = Entry::parse(&local, file).expect_err("not an address a listing may name");
    assert!(error.to_string().contains("https://"), "{error}");
}

#[test]
fn an_entry_file_names_the_plugin_it_holds() {
    let error = Entry::parse(
        &entry_text("com.example.word-filter"),
        "plugins/com.example.other.toml",
    )
    .expect_err("the file name says another plugin");
    assert!(error.to_string().contains("file name"), "{error}");
}

/// A WebP's header gives its size, which is how an icon is measured
/// without being decoded.
#[test]
fn an_icons_size_is_read_from_its_header() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&22u32.to_le_bytes());
    bytes.extend_from_slice(b"WEBP");
    bytes.extend_from_slice(b"VP8X");
    bytes.extend_from_slice(&10u32.to_le_bytes());
    bytes.push(0);
    bytes.extend_from_slice(&[0, 0, 0]);
    bytes.extend_from_slice(&[127, 0, 0]);
    bytes.extend_from_slice(&[127, 0, 0]);
    assert_eq!(webp_size(&bytes), Some((128, 128)));
    assert_eq!(webp_size(b"\x89PNG\r\n\x1a\n"), None);
}

#[test]
fn an_entry_is_a_plugin_unless_it_says_it_is_a_theme() {
    let file = "plugins/com.example.word-filter.toml";
    let old = entry_text("com.example.word-filter");
    let entry = Entry::parse(&old, file).expect("an entry from before themes");
    assert_eq!(entry.kind, Kind::Plugin);

    let with = |kind: &str| old.replacen("api = 1\n", &format!("api = 1\nkind = \"{kind}\"\n"), 1);
    let theme = with("theme").replace(
        "capabilities = [\"messages.read\"]\nnetwork = [\"api.example.com\"]\n",
        "",
    );
    assert_eq!(
        Entry::parse(&theme, file).expect("a theme").kind,
        Kind::Theme
    );

    // A theme has no code, so a theme asking for permissions is a mistake.
    let error = Entry::parse(&with("theme"), file).expect_err("a theme with permissions");
    assert!(error.to_string().contains("no code"), "{error}");
    // A kind this build doesn't know isn't read as a plugin.
    assert!(Entry::parse(&with("sound-pack"), file).is_err());
}
