use super::*;
use crate::themes::install::{Fetched, Themes};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

fn manifest(id: &str) -> String {
    format!(
        "theme_api = 1\nid = \"{id}\"\nname = \"Plum\"\nversion = \"1.0.0\"\n\
             [variants.dark]\nbase = \"yap\"\ncolours = {{ chat = \"#2a1a3a\" }}\n"
    )
}

/// A `.tar.gz` holding each `(path, bytes)` as a file, the path written
/// into the header as given, as a hostile archive might.
fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let encoder = flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast());
        let mut builder = tar::Builder::new(encoder);
        for (path, bytes) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_entry_type(tar::EntryType::Regular);
            // Written raw, so `..` and absolute paths get through.
            let name = &mut header.as_old_mut().name;
            name[..path.len()].copy_from_slice(path.as_bytes());
            header.set_cksum();
            builder.append(&header, *bytes).unwrap();
        }
        builder.into_inner().unwrap().finish().unwrap();
    }
    out
}

fn listing() -> toml::Table {
    let text = format!(
        "id = \"com.example.plum\"\n\
             name = \"Plum\"\n\
             author = \"Ada\"\n\
             repo = \"https://github.com/ada/plum\"\n\
             commit = \"{COMMIT}\"\n\
             sha256 = \"{}\"\n\
             description = \"Dusk.\"\n\
             preview = \"https://raw.githubusercontent.com/ada/plum/{COMMIT}/preview.png\"\n\
             dark = true\n",
        "a".repeat(64)
    );
    toml::from_str(&text).unwrap()
}

fn listing_block(table: &toml::Table) -> String {
    format!("[[themes]]\n{}", toml::to_string_pretty(table).unwrap())
}

#[test]
fn a_repository_address_reads_with_its_ref_and_folder() {
    let plain = Repository::parse("https://github.com/ada/plum.git/").unwrap();
    assert_eq!((plain.owner.as_str(), plain.name.as_str()), ("ada", "plum"));
    assert_eq!(
        (plain.reference.as_deref(), plain.path.as_str()),
        (None, "")
    );
    assert_eq!(
        plain.commit_url(),
        "https://api.github.com/repos/ada/plum/commits/HEAD"
    );
    let folder = Repository::parse("https://github.com/ada/themes/tree/v2/dusk/plum").unwrap();
    assert_eq!(folder.reference.as_deref(), Some("v2"));
    assert_eq!(folder.path, "dusk/plum");
    assert_eq!(folder.source(), "https://github.com/ada/themes");
    assert_eq!(
        folder.archive_url(COMMIT),
        format!("https://codeload.github.com/ada/themes/tar.gz/{COMMIT}")
    );
    for wrong in [
        "http://github.com/ada/plum",
        "https://gitlab.com/ada/plum",
        "https://github.com/ada",
        "https://github.com/ada/plum/blob/main/theme.toml",
        "https://github.com/ada/plum/tree/main/../etc",
        "https://github.com/../plum",
    ] {
        assert!(Repository::parse(wrong).is_err(), "{wrong}");
    }
}

#[test]
fn the_api_answers_with_a_commit_or_nothing_is_fetched() {
    assert_eq!(
        read_commit(format!("{COMMIT}\n").as_bytes()).unwrap(),
        COMMIT
    );
    assert!(read_commit(b"{\"message\": \"Not Found\"}").is_err());
}

#[test]
fn an_archive_unpacks_to_the_theme_in_its_folder() {
    let manifest = manifest("com.example.plum");
    let bytes = archive(&[
        ("ada-plum-0123/README.md", b"not the theme's"),
        ("ada-plum-0123/dusk/theme.toml", manifest.as_bytes()),
        ("ada-plum-0123/dusk/LICENSE", b"CC0"),
        ("ada-plum-0123/dusk/notes.txt", b"not named"),
    ]);
    let files = unpack(&bytes, "dusk").unwrap();
    assert_eq!(files.manifest, manifest);
    assert!(files.files.is_empty(), "only what theme.toml names");
    assert_eq!(files.licence.unwrap().0, PathBuf::from("LICENSE"));
    let error = unpack(&bytes, "").unwrap_err();
    assert!(error.contains("no theme.toml"), "{error}");
}

#[test]
fn an_archive_that_climbs_out_or_is_absolute_is_refused() {
    let manifest = manifest("com.example.plum");
    for hostile in [
        "ada-plum-0123/../../evil",
        "/etc/evil",
        "ada-plum-0123/dusk/../../../x",
    ] {
        let bytes = archive(&[
            ("ada-plum-0123/theme.toml", manifest.as_bytes()),
            (hostile, b"x"),
        ]);
        let error = unpack(&bytes, "").unwrap_err();
        assert!(error.contains("outside itself"), "{hostile}: {error}");
    }
}

#[test]
fn too_many_files_or_too_much_is_refused() {
    let names: Vec<String> = (0..=MAX_ARCHIVE_ENTRIES)
        .map(|index| format!("ada-plum-0123/{index}"))
        .collect();
    let entries: Vec<(&str, &[u8])> = names.iter().map(|name| (name.as_str(), &b""[..])).collect();
    let error = unpack(&archive(&entries), "").unwrap_err();
    assert!(error.contains("more than 4096 files"), "{error}");

    // A font over the limit, named by theme.toml.
    let manifest = "theme_api = 1\nid = \"com.example.plum\"\nname = \"Plum\"\nversion = \"1.0.0\"\n\
             [type.body]\nfont = \"fonts/Big.ttf\"\n\
             [variants.dark]\nbase = \"yap\"\n";
    let big = vec![0u8; (MAX_FONT_BYTES + 1) as usize];
    let bytes = archive(&[
        ("ada-plum-0123/theme.toml", manifest.as_bytes()),
        ("ada-plum-0123/fonts/Big.ttf", &big),
    ]);
    let error = unpack(&bytes, "").unwrap_err();
    assert!(error.contains("too large"), "{error}");

    // More files named than a theme may hold: every icon, and eight
    // sounds for every slot.
    use crate::themes::media::{ICONS, SoundSlot};
    let icons: Vec<String> = ICONS
        .iter()
        .map(|icon| format!("\"{icon}\" = \"icons/{icon}.svg\""))
        .collect();
    let sounds: Vec<String> = SoundSlot::ALL
        .iter()
        .map(|slot| {
            let files: Vec<String> = (0..8)
                .map(|index| format!("\"sounds/{}-{index}.wav\"", slot.name()))
                .collect();
            format!("\"{}\" = [{}]", slot.name(), files.join(", "))
        })
        .collect();
    let many = format!(
        "theme_api = 1\nid = \"com.example.plum\"\nname = \"Plum\"\nversion = \"1.0.0\"\n\
             [icons]\n{}\n[sounds]\n{}\n[variants.dark]\nbase = \"yap\"\n",
        icons.join("\n"),
        sounds.join("\n")
    );
    assert!(
        crate::themes::Package::parse(&many).unwrap().files().len() > MAX_THEME_FILES,
        "the fixture names enough files"
    );
    let bytes = archive(&[("ada-plum-0123/theme.toml", many.as_bytes())]);
    let error = unpack(&bytes, "").unwrap_err();
    assert!(error.contains("at most 256"), "{error}");

    // Garbage isn't an archive.
    assert!(unpack(b"not gzip", "").is_err());
}

#[test]
fn a_listed_theme_installs_only_with_the_files_it_was_listed_with() {
    let manifest = manifest("com.example.plum");
    let bytes = archive(&[("ada-plum-0123/theme.toml", manifest.as_bytes())]);
    let files = unpack(&bytes, "").unwrap();
    let pinned = digest(&files);
    verify(&files, &pinned).unwrap();
    let error = verify(&files, &"0".repeat(64)).unwrap_err();
    assert!(error.contains("aren't the ones"), "{error}");

    let fetched = Fetched::new(
        "https://github.com/ada/plum".into(),
        String::new(),
        COMMIT.into(),
        COMMIT.into(),
        files,
    )
    .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let themes = Themes::open(directory.path());
    themes.install(&fetched).unwrap();
    let installed = themes.installed();
    assert_eq!(installed[0].entry.rev, COMMIT);
    assert_eq!(
        installed[0].entry.store, pinned,
        "the digest names its store"
    );
}

#[test]
fn a_catalog_lists_its_good_entries_and_names_the_rest() {
    let good = listing_block(&listing());
    let digest = "b".repeat(64);
    let text = format!(
        "version = 1\n\
             {good}\n\
             {good}\n\
             [[themes]]\n\
             id = \"com.example.bad\"\nname = \"Bad\"\nauthor = \"\"\nrepo = \"https://gitlab.com/a/b\"\n\
             commit = \"{COMMIT}\"\nsha256 = \"{digest}\"\n\
             [[themes]]\n\
             id = \"com.example.short\"\nname = \"Short\"\nauthor = \"\"\nrepo = \"https://github.com/a/b\"\n\
             commit = \"abc\"\nsha256 = \"{digest}\"\n\
             [[themes]]\n\
             id = \"com.example.far\"\nname = \"Far\"\nauthor = \"\"\nrepo = \"https://github.com/a/b\"\n\
             commit = \"{COMMIT}\"\nsha256 = \"{digest}\"\npreview = \"https://example.com/p.png\"\n\
             [[themes]]\n\
             name = 3\n"
    );
    let catalog = read_catalog(text.as_bytes()).unwrap();
    assert_eq!(catalog.themes.len(), 1);
    let plum = &catalog.themes[0];
    assert_eq!((plum.name.as_str(), plum.modes()), ("Plum", "Dark"));
    let repository = plum.repository();
    assert_eq!(repository.reference.as_deref(), Some(COMMIT));
    assert_eq!(catalog.skipped.len(), 5, "{:?}", catalog.skipped);
    assert!(catalog.skipped[0].contains("twice"));
    assert!(catalog.skipped[1].contains("GitHub"));
    assert!(catalog.skipped[2].contains("commit"));
    assert!(catalog.skipped[3].contains("preview"));
    assert!(catalog.skipped[4].contains("entry 6"));
}

#[test]
fn a_listing_with_turned_or_hidden_text_is_left_out() {
    for (key, value) in [
        ("name", "Yap\u{202e}fast"),
        ("author", "Ada\nIcebreak team"),
        ("description", "Safe\u{200b}."),
    ] {
        let mut entry = listing();
        entry.insert(key.into(), toml::Value::String(value.into()));
        let text = format!("version = 1\n{}", listing_block(&entry));
        let catalog = read_catalog(text.as_bytes()).unwrap();
        assert!(catalog.themes.is_empty(), "{key}");
        assert!(catalog.skipped[0].contains(key), "{:?}", catalog.skipped);
    }
    let mut entry = listing();
    entry.insert("author".into(), toml::Value::String("a".repeat(10_000)));
    let text = format!("version = 1\n{}", listing_block(&entry));
    assert!(read_catalog(text.as_bytes()).unwrap().themes.is_empty());
}

#[test]
fn a_bad_or_later_catalog_is_refused_whole() {
    assert!(read_catalog(b"<html>offline</html>").is_err());
    let later = read_catalog(b"version = 2\nthemes = []\n").unwrap_err();
    assert!(later.contains("version 2"), "{later}");
    assert!(read_catalog(b"themes = []\n").is_err());
    let huge = vec![b' '; (MAX_CATALOG_BYTES + 1) as usize];
    assert!(read_catalog(&huge).is_err());
    assert!(read_catalog(b"version = 1\n").unwrap().themes.is_empty());
}
