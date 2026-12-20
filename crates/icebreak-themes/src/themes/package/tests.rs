use super::*;

const SMALL: &str = r##"theme_api = 1
id = "com.example.plum"
name = "Plum"
version = "1.0.0"

[variants.dark]
base = "yap"
colours = { chat = "#2a1a3a" }
"##;

#[test]
fn reads_a_theme_of_one_colour() {
    let package = Package::parse(SMALL).unwrap();
    assert_eq!(package.id, "com.example.plum");
    assert_eq!(package.modes(), vec![Mode::Dark]);
    let resolved = package.resolve(Mode::Dark).unwrap();
    assert_eq!(resolved.base, "yap");
    assert_eq!(resolved.paint("chat"), Some(&Paint::Colour(0xff2a_1a3a)));
    assert!(package.notes.is_empty(), "{:?}", package.notes);
}

fn with(key: &str, value: Value) -> Result<Package, Error> {
    let mut top: Value = toml::from_str(SMALL).unwrap();
    top[key] = value;
    Package::parse(&value_to_toml(&top))
}

#[test]
fn shown_fields_refuse_turned_split_or_hidden_text() {
    for (key, value) in [
        ("name", Value::from("Yap\u{202e}fast")),
        ("name", Value::from("Two\nlines")),
        ("description", Value::from("Looks safe\u{200b}")),
        ("authors", serde_json::json!(["Ada", "Yap\u{2066}fast"])),
        ("license", Value::from("MIT\u{202d}")),
        ("based_on", Value::from("https://github.com/a/b\u{feff}")),
        ("source", Value::from("https://github.com/a/b\r")),
    ] {
        let error = with(key, value).unwrap_err();
        assert!(error.0.contains(key), "{key}: {error}");
        assert!(error.0.contains("U+"), "{key}: {error}");
    }
    // The joiner emoji are built with still reads.
    assert!(with("name", Value::from("Plum \u{1f469}\u{200d}\u{1f4bb}")).is_ok());
}

#[test]
fn authors_are_capped_in_number_and_length() {
    let many: Vec<String> = (0..=MAX_AUTHORS).map(|n| format!("Ada {n}")).collect();
    assert!(with("authors", serde_json::json!(many)).is_err());
    assert!(with("authors", serde_json::json!(["a".repeat(200_000)])).is_err());
    assert!(with("authors", serde_json::json!([" "])).is_err());
    let fine = with("authors", serde_json::json!(["Ada", "Grace"])).unwrap();
    assert_eq!(fine.authors, ["Ada", "Grace"]);
    assert!(with("license", Value::from("x".repeat(MAX_SHORT_FIELD + 1))).is_err());
}

#[test]
fn file_names_windows_cant_hold_are_refused() {
    for name in [
        "art/sky.png:hidden",
        "art/NUL.png",
        "fonts/con",
        "art/com1.txt.png",
        "art/sky.png.",
        "art/sky /a.png",
        "art/what?.png",
    ] {
        assert!(relative(name, "preview").is_err(), "{name}");
    }
    for name in [
        "art/sky.png",
        "art/console.png",
        "art/com10.png",
        "art/nul-ish.png",
    ] {
        assert!(relative(name, "preview").is_ok(), "{name}");
    }
}

#[test]
fn a_variant_overrides_the_shared_layers() {
    let package = Package::parse(
        r##"theme_api = 1
id = "com.example.two"
name = "Two"
version = "1.0"

[colours]
accent = "#ff0000"
chat = "#101010"

[shape.button]
radius = 999

[variants.dark]
base = "yap"

[variants.light]
base = "sakura"
colours = { chat = "#fafafa" }
shape = { button = { radius = 2 } }
"##,
    )
    .unwrap();
    let dark = package.resolve(Mode::Dark).unwrap();
    let light = package.resolve(Mode::Light).unwrap();
    assert_eq!(dark.paint("chat"), Some(&Paint::Colour(0xff10_1010)));
    assert_eq!(light.paint("chat"), Some(&Paint::Colour(0xfffa_fafa)));
    assert_eq!(light.paint("accent"), Some(&Paint::Colour(0xffff_0000)));
    assert_eq!(dark.shapes[&Surface::Button].radius, Some(999.0));
    assert_eq!(light.shapes[&Surface::Button].radius, Some(2.0));
    assert!(!light.dark);
}

#[test]
fn shapes_the_screens_beyond_the_conversation() {
    let package = Package::parse(
        r##"theme_api = 1
id = "com.example.reach"
name = "Reach"
version = "1.0"

[shape]
call = { radius = 4 }
stream = { border = 2 }
toast = { radius = 999 }
picker = { radius = 18 }
popout = { radius = 6 }
scrollbar = { radius = 1, width = 4, hover_width = 9 }
toast_bar = { radius = 1 }
call_x = { width = 3 }

[variants.dark]
base = "yap"
"##,
    )
    .unwrap();
    let dark = package.resolve(Mode::Dark).unwrap();
    assert_eq!(dark.shapes[&Surface::Call].radius, Some(4.0));
    assert_eq!(dark.shapes[&Surface::Stream].border, Some(2.0));
    assert_eq!(dark.shapes[&Surface::Toast].radius, Some(999.0));
    assert_eq!(dark.shapes[&Surface::Picker].radius, Some(18.0));
    assert_eq!(dark.shapes[&Surface::Popout].radius, Some(6.0));
    let scrollbar = &dark.shapes[&Surface::Scrollbar];
    assert_eq!(
        (scrollbar.radius, scrollbar.width, scrollbar.hover_width),
        (Some(1.0), Some(4.0), Some(9.0))
    );
    assert_eq!(package.notes.len(), 2, "{:?}", package.notes);
    // Only scrollbars take a width, and only within their range.
    let other = Package::parse(&format!("{SMALL}\n[shape.call]\nwidth = 3\n")).unwrap();
    assert!(
        other
            .notes
            .iter()
            .any(|note| note.contains("shape.call.width")),
        "{:?}",
        other.notes
    );
    assert!(Package::parse(&format!("{SMALL}\n[shape.scrollbar]\nwidth = 20\n")).is_err());
}

#[test]
fn follows_the_app_when_it_ships_both_and_keeps_its_one_otherwise() {
    let only_dark = Package::parse(SMALL).unwrap();
    assert_eq!(only_dark.mode_for(Mode::Light), Mode::Dark);
    let both = Package::parse(&format!("{SMALL}\n[variants.light]\nbase = \"sakura\"\n")).unwrap();
    assert_eq!(both.mode_for(Mode::Light), Mode::Light);
    assert_eq!(both.mode_for(Mode::Dark), Mode::Dark);
}

#[test]
fn unknown_names_are_noted_not_refused() {
    let package = Package::parse(
        r##"theme_api = 1
id = "com.example.later"
name = "Later"
version = "1.0.0"

[haptics]
press = "short"

[parts]
message-row = { contract = "1.0" }
whole-window = {}

[variants.dark]
base = "yap"
colours = { sparkle = "#ffffff", danger = "#00ff00" }
shape = { hologram = { radius = 2 } }
effects = { footer = "decrypt" }
"##,
    )
    .unwrap();
    let notes = package.notes.join("\n");
    for expected in [
        "\"haptics\"",
        "parts.message-row\" needs a later Icebreak",
        "parts.whole-window",
        "sparkle",
        "danger\" can't be set",
        "hologram",
        "footer",
    ] {
        assert!(notes.contains(expected), "{expected} in {notes}");
    }
    assert!(
        package
            .resolve(Mode::Dark)
            .unwrap()
            .paint("danger")
            .is_none()
    );
}

#[test]
fn refuses_values_out_of_range_with_their_place() {
    let error = Package::parse(
        r##"theme_api = 1
id = "com.example.big"
name = "Big"
version = "1.0.0"

[variants.dark]
base = "yap"
spacing = { avatar_size = 400 }
"##,
    )
    .unwrap_err();
    assert!(
        error.0.contains("variants.dark.spacing.avatar_size"),
        "{error}"
    );
    assert!(error.0.contains("24 to 56"), "{error}");
}

#[test]
fn refuses_another_api_and_a_bad_id() {
    let later = SMALL.replace("theme_api = 1", "theme_api = 2");
    assert!(
        Package::parse(&later)
            .unwrap_err()
            .0
            .contains("theme API 2")
    );
    let id = SMALL.replace("com.example.plum", "Plum Theme");
    assert!(Package::parse(&id).unwrap_err().0.contains("reverse-DNS"));
}

#[test]
fn files_stay_inside_the_folder_and_are_never_links() {
    for (path, says) in [
        ("https://example.com/font.ttf", "never links"),
        ("../secret.ttf", "inside the theme's folder"),
        ("/etc/passwd.ttf", "inside the theme's folder"),
        ("fonts\\\\Body.ttf", "isn't a path"),
        ("fonts/Body.woff2", ".ttf or .otf"),
    ] {
        let text = SMALL.replace(
            r##"colours = { chat = "#2a1a3a" }"##,
            &format!(r#"type = {{ body = {{ font = "{path}" }} }}"#),
        );
        let error = Package::parse(&text).unwrap_err();
        assert!(error.0.contains(says), "{path}: {error}");
    }
    let fine = SMALL.replace(
        r##"colours = { chat = "#2a1a3a" }"##,
        r#"type = { body = { font = "./fonts/Body.ttf", size = 15 } }"#,
    );
    let package = Package::parse(&fine).unwrap();
    assert_eq!(package.files(), vec![PathBuf::from("fonts/Body.ttf")]);
}

#[test]
fn reads_gradients_only_where_a_brush_goes() {
    let text = SMALL.replace("\"#2a1a3a\"", "\"linear(135deg, #ff71ce, #01cdfe 80%)\"");
    let resolved = Package::parse(&text).unwrap().resolve(Mode::Dark).unwrap();
    assert_eq!(
        resolved.paint("chat"),
        Some(&Paint::Linear {
            angle: 135.0,
            stops: vec![(0xffff_71ce, 0.0), (0xff01_cdfe, 0.8)]
        })
    );
    let text = SMALL.replace(
        r##"chat = "#2a1a3a""##,
        r##"text = "linear(#ffffff, #000000)""##,
    );
    assert!(
        Package::parse(&text)
            .unwrap_err()
            .0
            .contains("can't be a gradient")
    );
}

#[test]
fn reads_declared_animations_and_effects() {
    let text = SMALL.replace(
        r##"colours = { chat = "#2a1a3a" }"##,
        r##"animations = [
    { slot = "window", property = "opacity", values = [0, 0.04, 0], period = 120, steps = 3 },
    { slot = "unread", property = "scale", values = [1, 1.2], period = 800, easing = "ease-in-out", repeat = "alternate" }
]
effects = { "channel.name" = "decrypt", "profile.name" = { effect = "typewriter", duration = 900 } }"##,
    );
    let resolved = Package::parse(&text).unwrap().resolve(Mode::Dark).unwrap();
    assert_eq!(resolved.animations.len(), 2);
    assert!(
        resolved.animations[0].heavy,
        "the whole window is always heavy"
    );
    assert_eq!(resolved.animations[1].repeat, Repeat::Alternate);
    assert_eq!(resolved.effects.len(), 2);
    let wrong = text.replace("property = \"scale\"", "property = \"tint\"");
    assert!(Package::parse(&wrong).unwrap_err().0.contains("only moves"));
}

#[test]
fn a_density_is_a_starting_point_for_named_spacing() {
    let text = SMALL.replace(
        r##"colours = { chat = "#2a1a3a" }"##,
        r#"spacing = { density = "compact", avatar_size = 28 }"#,
    );
    let spacing = Package::parse(&text)
        .unwrap()
        .resolve(Mode::Dark)
        .unwrap()
        .spacing;
    assert_eq!(spacing.avatar_size, Some(28.0));
    assert_eq!(spacing.message_group_gap, Some(6.0));
}

#[test]
fn reads_header_and_title_sizes_and_the_newer_colours() {
    let text = SMALL.replace(
        r##"colours = { chat = "#2a1a3a" }"##,
        r##"colours = { pill = "#3fd6b8", row-selected = "#2a4c5c", code = "#101010", composer-focus = "#ffffff80" }
type = { headings = { header_size = 18, title_size = 28 }, body = { weight = 300 } }"##,
    );
    let resolved = Package::parse(&text).unwrap().resolve(Mode::Dark).unwrap();
    assert_eq!(resolved.paint("pill"), Some(&Paint::Colour(0xff3f_d6b8)));
    assert_eq!(resolved.types[&Role::Headings].header_size, Some(18.0));
    assert_eq!(resolved.types[&Role::Headings].title_size, Some(28.0));
    assert_eq!(resolved.types[&Role::Body].weight, Some(300));
}

#[test]
fn a_custom_theme_exports_as_a_package_that_reads_back() {
    let text = export(
        "Plum Night!",
        "Ada",
        "yap",
        true,
        &[("chat", 0xff2a_1a3a), ("danger", 0xff00_ff00)],
    );
    let package = Package::parse(&text).unwrap();
    assert_eq!(package.id, "local.plum-night");
    assert_eq!(package.name, "Plum Night!");
    assert_eq!(package.authors, ["Ada"]);
    assert_eq!(package.version, "1.0.0");
    assert_eq!(package.license.as_deref(), Some("CC0-1.0"));
    let resolved = package.resolve(Mode::Dark).unwrap();
    assert_eq!(resolved.paint("chat"), Some(&Paint::Colour(0xff2a_1a3a)));
    assert!(
        resolved.paint("danger").is_none(),
        "the danger colours stay Icebreak's"
    );
    assert_eq!(folder_name("Plum Night!"), "plum-night");
}

#[test]
fn a_custom_themes_own_parts_export_by_a_packages_names() {
    let mut custom: crate::theme::Custom = toml::from_str(
        r##"id = "custom:1"
name = "Frame"
base = "nord"

[colours]
chat = "#000000"
header = "#0a141d"
pill = "#d5a85a"
"##,
    )
    .unwrap();
    // The folder's own header keeps its text; the theme's ground wins.
    let layers = r##"[shape.header]
ground = "#ffffff"
text = "#eeeeee"

[variants.dark.shape.header]
ground = "#ff0000"
"##;
    let text = export_custom(&custom, "", Some(layers)).unwrap();
    let resolved = Package::parse(&text).unwrap().resolve(Mode::Dark).unwrap();
    assert_eq!(resolved.paint("pill"), Some(&Paint::Colour(0xffd5_a85a)));
    assert_eq!(resolved.paint("chat"), Some(&Paint::Colour(0xff00_0000)));
    let header = &resolved.shapes[&Surface::Header];
    assert_eq!(header.ground, Some(Paint::Colour(0xff0a_141d)));
    assert_eq!(header.text, Some(0xffee_eeee));
    // Unset, they stay out: the package's own follow them as before.
    custom.parts = crate::theme::Parts::default();
    let text = export_custom(&custom, "", None).unwrap();
    let resolved = Package::parse(&text).unwrap().resolve(Mode::Dark).unwrap();
    assert!(resolved.paint("pill").is_none());
    assert!(!resolved.shapes.contains_key(&Surface::Header));
}

#[test]
fn a_part_for_a_contract_icebreak_offers_is_quiet() {
    // No part is offered yet, so every declared part is noted; this keeps
    // the note's wording for the major mismatch honest once one is.
    let package = Package::parse(&format!(
        "{SMALL}\n[parts.member-row]\ncontract = \"2.0\"\n"
    ))
    .unwrap();
    assert!(package.notes.iter().any(|note| note.contains("member-row")));
}
