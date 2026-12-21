use super::*;

#[test]
pub(super) fn a_file_that_isnt_a_font_is_refused_plainly() {
    let refused = inspect_font(b"definitely not a font").expect_err("refused");
    assert_eq!(refused, NOT_A_FONT);
    let png = jpeg(&solid(4, 4, |_, _| [1, 2, 3]));
    assert!(
        inspect_font(&png)
            .expect_err("refused")
            .starts_with(NOT_A_FONT)
    );
    let large = vec![0u8; (MAX_FONT_BYTES + 1) as usize];
    assert!(
        inspect_font(&large)
            .expect_err("refused")
            .contains("larger than 4 MB")
    );
}

#[test]
pub(super) fn a_font_is_read_for_its_name_licence_and_letters() {
    let facts =
        inspect_font(font("AtkinsonHyperlegibleNext-Regular.ttf").unwrap()).expect("a font");
    assert_eq!(facts.family, "Atkinson Hyperlegible Next");
    assert_eq!(facts.extension, "ttf");
    assert!(
        !facts.partial,
        "Atkinson Hyperlegible Next draws all of basic Latin"
    );
    // Néo-castel has no ^ or ~ (docs/third-party/fonts.md).
    let medieval =
        include_bytes!("../../../../../../assets/fonts/display-names/DisplayName-Medieval.otf");
    let facts = inspect_font(medieval).expect("a font");
    assert!(facts.partial);
    assert_eq!(facts.extension, "otf");
}

#[test]
pub(super) fn an_imported_font_is_copied_into_the_theme_and_carried_by_it() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    let bytes =
        include_bytes!("../../../../../../assets/fonts/display-names/DisplayName-Medieval.otf");
    let imported = store_font(folder.path(), bytes).expect("kept");
    assert!(
        imported.file.starts_with("fonts/") && imported.file.ends_with(".otf"),
        "{}",
        imported.file
    );
    assert_eq!(
        std::fs::read(folder.path().join(&imported.file)).expect("copied"),
        bytes
    );
    let spec = Spec {
        body: "readable".to_owned(),
        headings: Some(imported.file.clone()),
        fonts: vec![imported.clone()],
        ..Spec::default()
    };
    let derived = derive(&spec);
    write_folder(folder.path(), &spec, "Castle", "custom:2", &derived, font).expect("written");
    let files = Files::read(folder.path()).expect("read back");
    assert!(
        files.files.contains_key(Path::new(&imported.file)),
        "the theme names its font"
    );
    assert_eq!(check(&files, Strictness::Install).reason(), None);
    let value: Value = toml::from_str(&files.manifest).expect("TOML");
    assert_eq!(value["type"]["headings"]["font"], json!(imported.file));
    assert!(
        value["description"]
            .as_str()
            .unwrap()
            .contains(&imported.family)
    );
    let licence = std::fs::read_to_string(folder.path().join("LICENSE")).expect("a licence");
    assert!(licence.contains(&imported.file) && licence.contains("allowed to share"));
    // A copy, as an export makes, carries the font too.
    let export = tempfile::tempdir().expect("a temporary folder");
    export_folder(folder.path(), &export.path().join("castle")).expect("copied");
    assert!(export.path().join("castle").join(&imported.file).is_file());
}

#[test]
pub(super) fn an_export_never_removes_what_is_already_there() {
    let theme = tempfile::tempdir().expect("a temporary folder");
    std::fs::write(theme.path().join("theme.toml"), "").expect("written");
    let home = tempfile::tempdir().expect("a temporary folder");
    let projects = home.path().join("projects");
    std::fs::create_dir(&projects).expect("made");
    std::fs::write(projects.join("notes.txt"), "mine").expect("written");
    assert!(export_folder(theme.path(), &projects).is_err());
    assert_eq!(
        std::fs::read_to_string(projects.join("notes.txt")).expect("kept"),
        "mine"
    );
    assert!(!projects.join("theme.toml").exists());
    // A file of that name is refused too; an empty folder takes the export.
    std::fs::write(home.path().join("file"), "x").expect("written");
    assert!(export_folder(theme.path(), &home.path().join("file")).is_err());
    std::fs::create_dir(home.path().join("empty")).expect("made");
    export_folder(theme.path(), &home.path().join("empty")).expect("exported");
    assert!(home.path().join("empty").join("theme.toml").is_file());
}

#[test]
pub(super) fn a_save_that_fails_halfway_keeps_the_saved_theme() {
    let saved = tempfile::tempdir().expect("a temporary folder");
    let target = saved.path().join("1");
    std::fs::create_dir(&target).expect("made");
    std::fs::write(target.join("theme.toml"), "saved").expect("written");
    // A draft that isn't there can't be copied: the saved theme stays.
    let missing = saved.path().join("no draft");
    assert!(copy_folder(&missing, &target).is_err());
    assert_eq!(
        std::fs::read_to_string(target.join("theme.toml")).expect("kept"),
        "saved"
    );
    assert!(!saved.path().join("1.incoming").exists());
    // A draft that is replaces it whole.
    let draft = tempfile::tempdir().expect("a temporary folder");
    std::fs::write(draft.path().join("theme.toml"), "new").expect("written");
    copy_folder(draft.path(), &target).expect("copied");
    assert_eq!(
        std::fs::read_to_string(target.join("theme.toml")).expect("read"),
        "new"
    );
}

#[test]
pub(super) fn a_font_that_isnt_one_is_never_copied() {
    let folder = tempfile::tempdir().expect("a temporary folder");
    assert!(store_font(folder.path(), b"nope").is_err());
    assert!(!folder.path().join("fonts").exists());
}

#[test]
pub(super) fn hovers_are_washes_that_keep_text_readable_on_every_ground() {
    // A picture's colours as the creator reads them: bright, middling and
    // dark, and the grey-brown of the theme that showed a solid slab.
    let pictures = [
        solid(64, 64, |_, _| [250, 245, 235]),
        solid(64, 64, |_, _| [128, 120, 118]),
        solid(64, 64, |x, y| {
            if (x / 8 + y / 8) % 2 == 0 {
                [255, 255, 255]
            } else {
                [20, 18, 18]
            }
        }),
        solid(64, 64, |_, _| [0x1f, 0x1e, 0x1e]),
    ]
    .map(|picture| {
        let bytes = jpeg(&picture);
        let prepared = prepare_picture(&bytes).expect("a picture");
        let folder = tempfile::tempdir().expect("a temporary folder for this picture");
        store_picture(folder.path(), &bytes).expect("kept");
        (prepared.picture, folder)
    });
    let plain = tempfile::tempdir().expect("a temporary folder for solid backgrounds");
    let mut tried = 0;
    for hue in (0..360).step_by(45) {
        for (lightness, chroma) in [(0.45, 0.15), (0.7, 0.18), (0.95, 0.04)] {
            for ground in [0x1e1f24, 0x1f1e1e, 0x2a1a3a, 0x0b3d2e, 0xf0e6ff] {
                for background in [Background::Dark, Background::Light, Background::Picture] {
                    for glass in [false, true] {
                        let index = tried;
                        tried += 1;
                        let picture = &pictures[index % pictures.len()];
                        let spec = Spec {
                            accent: from_lch([lightness, chroma, f64::from(hue)]),
                            ground,
                            background,
                            glass,
                            dim: [0, 35, 100][index % 3],
                            picture: (background == Background::Picture).then(|| picture.0.clone()),
                            ..Spec::default()
                        };
                        let derived = derive(&spec);
                        let get = |token: &str| derived.colour(token).expect(token);
                        // Washes, not grounds: see-through, white on dark and
                        // black on light, so a picture shows through a hovered
                        // row.
                        for wash in WASHES {
                            let alpha = get(wash) >> 24;
                            assert!(
                                (0x08..=0x20).contains(&alpha),
                                "{wash} {:08x} ({spec:?})",
                                get(wash)
                            );
                            let rgb = get(wash) & 0xff_ffff;
                            assert_eq!(
                                rgb,
                                if derived.dark { 0xffffff } else { 0x000000 },
                                "{wash} ({spec:?})"
                            );
                        }
                        // Text on a hovered row reads, over each ground…
                        for wash in WASHES {
                            for surface in ["sidebar", "panel", "chat", "field", "raised"] {
                                let under = washed(get(wash), get(surface));
                                for ink in ["text", "secondary", "muted", "link", "accent-text"] {
                                    let reads = contrast(get(ink), under);
                                    assert!(
                                        reads >= READABLE,
                                        "{ink} on {wash} over {surface}: {reads:.2} ({spec:?})"
                                    );
                                }
                            }
                        }
                        // …and over the art, as `check::art` measures it.
                        if let Some(mean) = art_mean(&spec) {
                            let art = dimmed(mean, derived.dim);
                            let unders: Vec<u32> = if spec.glass {
                                ["sidebar", "chat", "panel"]
                                    .iter()
                                    .map(|surface| mix(art, get(surface), derived.glass_opacity))
                                    .collect()
                            } else {
                                vec![art]
                            };
                            for under in unders {
                                for wash in WASHES {
                                    let lit = washed(get(wash), under);
                                    for (ink, needed) in [
                                        ("text", READABLE),
                                        ("secondary", check::art::HINT),
                                        ("muted", check::art::HINT),
                                    ] {
                                        let reads = contrast(get(ink), lit);
                                        assert!(
                                            reads >= needed,
                                            "{ink} on {wash} over the art: {reads:.2} ({spec:?})"
                                        );
                                    }
                                }
                            }
                        }
                        // And the theme still installs.
                        let folder = if background == Background::Picture {
                            picture.1.path()
                        } else {
                            plain.path()
                        };
                        assert_eq!(refused_in(folder, &spec, &derived), None, "{spec:?}");
                    }
                }
            }
        }
    }
    assert!(tried >= 700);
}

#[test]
pub(super) fn a_see_through_spec_writes_a_window_layer_that_resolves() {
    use crate::themes::package::{Mode, Package};
    use crate::themes::window::{Look, Window};
    let spec = Spec {
        window: Window {
            amount: 40,
            look: Look::Frosted,
            grain: false,
            ..Window::default()
        },
        ..Spec::default()
    };
    let text = manifest(&spec, "Mine", "custom:4", &derive(&spec));
    let package = Package::parse(&text).expect("a package");
    let window = package
        .resolve(Mode::Dark)
        .expect("resolved")
        .window
        .expect("a window");
    assert_eq!(
        (window.amount, window.look, window.grain),
        (40, Look::Frosted, false)
    );
    // It still installs: the contrast over a white desktop is a warning, not
    // a refusal.
    assert_eq!(refused(&spec), None);
}
