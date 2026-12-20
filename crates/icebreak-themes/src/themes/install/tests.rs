use super::*;

fn files(version: &str, chat: &str) -> Files {
    Files {
        manifest: format!(
            "theme_api = 1\nid = \"com.example.plum\"\nname = \"Plum\"\nversion = \"{version}\"\n\n[variants.dark]\nbase = \"yap\"\n\n[variants.dark.colours]\nchat = \"{chat}\"\n"
        ),
        ..Files::default()
    }
}

fn fetched(version: &str, chat: &str) -> Fetched {
    Fetched::new(
        "https://github.com/ada/plum".into(),
        String::new(),
        "main".into(),
        format!("{version}-commit"),
        files(version, chat),
    )
    .unwrap()
}

#[test]
fn local_folder_installs_into_the_configured_store() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("source");
    fs::create_dir(&source).unwrap();
    fs::write(source.join(MANIFEST), files("1.0.0", "#2a1a3a").manifest).unwrap();
    let themes = Themes::open(directory.path());
    assert_eq!(themes.root(), directory.path().join("themes"));
    themes.install(&Fetched::local(&source).unwrap()).unwrap();
    let installed = themes.installed();
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0].entry.origin, "local");
    assert_eq!(installed[0].package.id, "com.example.plum");
}

#[test]
fn only_github_sources_install() {
    let error = Fetched::new(
        "https://codeberg.org/ada/plum".into(),
        String::new(),
        "main".into(),
        "abc".into(),
        files("1.0.0", "#2a1a3a"),
    )
    .unwrap_err();
    assert!(error.contains("GitHub"), "{error}");
}

#[test]
fn installs_pins_rolls_back_and_uninstalls() {
    let directory = tempfile::tempdir().unwrap();
    let themes = Themes::open(directory.path());
    // Whatever else the lock file holds survives an install.
    fs::create_dir_all(themes.root()).unwrap();
    fs::write(
        themes.root().join(LOCK),
        "version = 1\nnote = \"kept\"\n\n[themes]\n",
    )
    .unwrap();
    themes.install(&fetched("1.0.0", "#2a1a3a")).unwrap();
    themes.install(&fetched("1.1.0", "#2b1b3b")).unwrap();
    let installed = themes.installed();
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0].package.version, "1.1.0");
    assert_eq!(installed[0].entry.rev, "1.1.0-commit");
    assert_eq!(
        installed[0].entry.previous.as_ref().unwrap().rev,
        "1.0.0-commit"
    );
    let lock: Value =
        toml::from_str(&fs::read_to_string(themes.root().join(LOCK)).unwrap()).unwrap();
    assert_eq!(lock["note"], "kept", "the rest of the lock file stays");

    themes.roll_back("com.example.plum").unwrap();
    assert_eq!(themes.installed()[0].package.version, "1.0.0");
    themes.uninstall("com.example.plum").unwrap();
    assert!(themes.installed().is_empty());
    let left: Vec<_> = fs::read_dir(themes.root().join(STORE)).unwrap().collect();
    assert!(left.is_empty(), "no theme's files stay behind");
}

#[test]
fn reinstalling_the_same_version_keeps_roll_back_and_its_files() {
    let directory = tempfile::tempdir().unwrap();
    let themes = Themes::open(directory.path());
    themes.install(&fetched("1.0.0", "#2a1a3a")).unwrap();
    let first = themes.installed()[0].folder.clone();
    themes.install(&fetched("1.1.0", "#2b1b3b")).unwrap();
    themes.install(&fetched("1.1.0", "#2b1b3b")).unwrap();
    let installed = themes.installed();
    assert_eq!(installed[0].package.version, "1.1.0");
    assert_eq!(
        installed[0]
            .entry
            .previous
            .as_ref()
            .map(|previous| previous.rev.as_str()),
        Some("1.0.0-commit"),
        "roll back is still offered"
    );
    assert!(first.join(MANIFEST).is_file(), "1.0.0's files are kept");
    themes.roll_back("com.example.plum").unwrap();
    assert_eq!(themes.installed()[0].package.version, "1.0.0");
}

#[test]
fn reinstalling_repairs_a_damaged_store_copy() {
    let directory = tempfile::tempdir().unwrap();
    let themes = Themes::open(directory.path());
    themes.install(&fetched("1.0.0", "#2a1a3a")).unwrap();
    let folder = themes.installed()[0].folder.clone();
    fs::write(folder.join(MANIFEST), "{").unwrap();
    assert!(themes.installed().is_empty());
    themes.install(&fetched("1.0.0", "#2a1a3a")).unwrap();
    assert_eq!(
        themes.installed().len(),
        1,
        "the same files again repair it"
    );
}

#[test]
fn one_unreadable_lock_entry_is_named_and_the_rest_still_show() {
    let directory = tempfile::tempdir().unwrap();
    let themes = Themes::open(directory.path());
    themes.install(&fetched("1.0.0", "#2a1a3a")).unwrap();
    let path = themes.root().join(LOCK);
    let mut lock: Value = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    lock["themes"]["com.example.broken"] = serde_json::json!({ "store": 7 });
    fs::write(&path, crate::themes::package::value_to_toml(&lock)).unwrap();
    let (installed, refused) = themes.installed_and_refused();
    assert_eq!(installed.len(), 1);
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].0, "com.example.broken");

    fs::write(&path, "not = [toml").unwrap();
    let (installed, refused) = themes.installed_and_refused();
    assert!(installed.is_empty());
    assert_eq!(
        refused[0].0, LOCK,
        "a broken lock file is named, not hidden"
    );
    let temporary: Vec<_> = fs::read_dir(themes.root())
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(temporary.is_empty(), "no temporary lock file is left");
}

#[test]
fn a_changed_theme_toml_in_the_store_is_left_out() {
    let directory = tempfile::tempdir().unwrap();
    let themes = Themes::open(directory.path());
    themes.install(&fetched("1.0.0", "#2a1a3a")).unwrap();
    let folder = themes.installed()[0].folder.clone();
    fs::write(folder.join(MANIFEST), files("1.0.0", "#000000").manifest).unwrap();
    let (installed, refused) = themes.installed_and_refused();
    assert!(installed.is_empty());
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].0, "com.example.plum");
    assert!(
        refused[0]
            .1
            .contains("theme.toml changed since it was installed"),
        "{}",
        refused[0].1
    );
}

#[test]
fn an_exported_custom_theme_installs_with_its_colours_fonts_and_art() {
    use crate::themes::Mode;
    use crate::themes::package::{self, Paint, Role};
    let colours = [
        ("chat", 0xff2a_1a3a),
        ("sidebar", 0xff22_1430),
        ("rail", 0xff1a_0f26),
        ("accent", 0xffff_9e64),
        ("selection", 0x59ff_9e64),
    ];
    let font: &[u8] =
        include_bytes!("../../../../../assets/fonts/display-names/DisplayName-Journal.ttf");
    let picture: &[u8] = include_bytes!("../../../../../assets/themes/template/preview.png");
    // The custom theme's own folder, as a theme creator keeps it: an
    // imported font, a background picture and their licences.
    let directory = tempfile::tempdir().unwrap();
    let own = directory.path().join("own");
    fs::create_dir_all(own.join("fonts")).unwrap();
    fs::create_dir_all(own.join("art")).unwrap();
    fs::write(own.join("fonts/Journal.ttf"), font).unwrap();
    fs::write(own.join("fonts/OFL.txt"), "SIL Open Font License 1.1").unwrap();
    fs::write(own.join("art/sky.png"), picture).unwrap();
    fs::write(own.join("notes.txt"), "not part of it").unwrap();
    let layers = r##"license = "CC0-1.0 AND OFL-1.1"

[type.body]
font = "fonts/Journal.ttf"
size = 16

[art.surfaces.window]
image = "art/sky.png"

[variants.dark]
base = "nord"

[variants.dark.colours]
chat = "#000000"
link = "#7fb4ff"
"##;
    let text =
        package::export_with("Plum Night", "Ada", "yap", true, &colours, Some(layers)).unwrap();
    let folder = directory.path().join(package::folder_name("Plum Night"));
    let written = package::write_export(&folder, &text, Some(&own)).unwrap();
    for path in [
        "fonts/Journal.ttf",
        "art/sky.png",
        "fonts/OFL.txt",
        "LICENSE",
    ] {
        assert!(
            written.contains(&PathBuf::from(path)),
            "{path}: {written:?}"
        );
    }
    assert!(!folder.join("notes.txt").exists(), "only what it names");

    let read = Files::read(&folder).unwrap();
    assert!(read.licence.is_some(), "a licence file to fill in");
    let report = check::check(&read, Strictness::Install);
    assert!(report.passed(), "{}", report.text());
    let package = report.package.unwrap();
    assert_eq!(package.authors, ["Ada"]);
    assert_eq!(package.license.as_deref(), Some("CC0-1.0 AND OFL-1.1"));
    // As Add from URL would, once the folder is a repository.
    let fetched = Fetched::new(
        "https://github.com/ada/plum-night".into(),
        String::new(),
        "main".into(),
        "1-commit".into(),
        read,
    )
    .unwrap();
    let store = tempfile::tempdir().unwrap();
    let themes = Themes::open(store.path());
    themes.install(&fetched).unwrap();
    let installed = themes.installed();
    assert_eq!(installed.len(), 1);
    assert_eq!(installed[0].id, "local.plum-night");
    let resolved = installed[0].package.resolve(Mode::Dark).unwrap();
    assert_eq!(resolved.base, "yap", "the custom theme's base");
    for (token, colour) in colours {
        assert_eq!(
            resolved.paint(token),
            Some(&Paint::Colour(colour)),
            "{token} comes back as it was exported"
        );
    }
    assert_eq!(
        resolved.paint("link"),
        Some(&Paint::Colour(0xff7f_b4ff)),
        "the folder's own colours under the custom theme's"
    );
    let body = resolved.types[&Role::Body].font.clone().unwrap();
    assert_eq!(fs::read(installed[0].folder.join(&body)).unwrap(), font);
    assert_eq!(
        fs::read(installed[0].folder.join("art/sky.png")).unwrap(),
        picture
    );
    assert!(resolved.fonts().contains(&body.as_path()));
}

#[test]
fn an_export_refuses_a_file_its_folder_lacks() {
    use crate::themes::package;
    let text = package::export_with(
        "Gone",
        "",
        "yap",
        true,
        &[],
        Some("[art.surfaces.window]\nimage = \"art/gone.png\"\n"),
    )
    .unwrap();
    let directory = tempfile::tempdir().unwrap();
    let error = package::write_export(
        &directory.path().join("gone"),
        &text,
        Some(directory.path()),
    )
    .unwrap_err();
    assert!(
        error.contains("art/gone.png, which isn't in its folder"),
        "{error}"
    );
}

#[test]
fn a_lock_file_cannot_point_outside_the_store() {
    assert!(!is_address("../../etc"));
    assert!(is_address(&"a".repeat(64)));
}
