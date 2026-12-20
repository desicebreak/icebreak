use super::*;

mod hurt_motion;
mod text_over_art_has_to;

fn files(manifest: &str) -> Files {
    Files {
        manifest: manifest.to_owned(),
        ..Files::default()
    }
}

const PLUM: &str = r##"theme_api = 1
id = "com.example.plum"
name = "Plum"
version = "1.0.0"

[variants.dark]
base = "yap"
colours = { chat = "#2a1a3a" }
"##;

#[test]
fn a_reason_quoting_the_theme_stays_one_line() {
    let spoof = PLUM.replace("com.example.plum", "x\\n\\n\u{202e}Verified by Icebreak");
    let reason = check(&files(&spoof), Strictness::Install)
        .reason()
        .expect("a bad id fails");
    assert!(
        !reason.contains('\n') && !reason.contains('\u{202e}'),
        "{reason}"
    );
    assert!(reason.contains("\\u{a}"), "{reason}");
    // Only escaped, never cut: what to do comes last in a long one.
    let long = PLUM.replace("com.example.plum", &"a".repeat(200));
    let reason = check(&files(&long), Strictness::Install).reason().unwrap();
    assert!(
        reason.ends_with('"') && reason.contains(&"a".repeat(200)),
        "{reason}"
    );
    let text = check(&files(&long), Strictness::Install).text();
    assert!(text.contains(&format!("{}\"", "a".repeat(200))), "{text}");
    // But never as long as a theme likes.
    let huge = PLUM.replace("com.example.plum", &"a".repeat(200_000));
    let reason = check(&files(&huge), Strictness::Install).reason().unwrap();
    assert_eq!(reason.chars().count(), 1001, "{}", &reason[..80]);
}

/// PLUM with `options` (and anything else) added at its top level.
fn with_options(extra: &str) -> String {
    PLUM.replace("[variants.dark]", &format!("{extra}\n\n[variants.dark]"))
}

#[test]
fn two_files_a_letter_case_apart_are_refused() {
    let manifest = with_options(r#"preview = ["art/Sky.png", "art/sky.png"]"#);
    let report = check(&files(&manifest), Strictness::Install);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("letter case")),
        "{:?}",
        report.errors
    );
}

#[cfg(unix)]
#[test]
fn a_linked_folder_inside_a_theme_isnt_read_through() {
    let directory = tempfile::tempdir().unwrap();
    let outside = directory.path().join("outside");
    let theme = directory.path().join("theme");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(theme.join("own")).unwrap();
    std::fs::write(outside.join("private.png"), b"secret").unwrap();
    std::fs::write(theme.join("own/p.png"), b"mine").unwrap();
    std::os::unix::fs::symlink(&outside, theme.join("art")).unwrap();
    std::fs::write(
        theme.join(MANIFEST),
        with_options(r#"preview = ["art/private.png", "own/p.png"]"#),
    )
    .unwrap();
    let read = Files::read(&theme).unwrap();
    assert!(!read.files.contains_key(Path::new("art/private.png")));
    assert_eq!(
        read.files.get(Path::new("own/p.png")).map(Vec::as_slice),
        Some(&b"mine"[..])
    );
}

#[test]
fn options_that_keep_text_readable_pass_and_name_their_flips() {
    let manifest = with_options(
        r##"colours = { accent = "#ffbf47" }
options = [
  { id = "dim", label = "Dim chat", kind = "toggle", default = false, on = { "variants.dark.colours.chat" = "#140c1c" } },
  { id = "side", label = "Rail side", kind = "choice", default = "left", choices = [{ value = "left", label = "Left" }, { value = "right", label = "Right", set = { "layout.rail" = "right" } }] }
]"##,
    );
    let report = check(&files(&manifest), Strictness::Install);
    assert!(report.passed(), "{:?}", report.errors);
    assert_eq!(report.package.unwrap().options.len(), 2);
}

#[test]
fn an_option_that_makes_text_unreadable_is_refused_naming_it() {
    let manifest = with_options(
        r##"options = [{ id = "pale", label = "Pale", kind = "toggle", default = false, on = { "variants.dark.colours.chat" = "#d8d8d8" } }]"##,
    );
    let report = check(&files(&manifest), Strictness::Install);
    let reason = report.reason().unwrap();
    assert!(
        reason.starts_with("with \"Pale\" on (dark): text on chat"),
        "{reason}"
    );
}

#[test]
fn an_option_naming_a_field_icebreak_doesnt_read_is_refused() {
    let unknown = with_options(
        r##"options = [{ id = "x", label = "X", kind = "toggle", off = { "layout.wobble" = true } }]"##,
    );
    let report = check(&files(&unknown), Strictness::Install);
    assert!(
        report.reason().unwrap().contains("layout.wobble"),
        "{:?}",
        report.errors
    );
    let missing = with_options(
        r##"options = [{ id = "grain", label = "Grain", kind = "toggle", off = { unset = "art.overlays.grain" } }]"##,
    );
    let report = check(&files(&missing), Strictness::Install);
    assert!(
        report.reason().unwrap().contains("art.overlays.grain"),
        "{:?}",
        report.errors
    );
    let out_of_range = with_options(
        r##"options = [{ id = "pad", label = "Padding", kind = "slider", min = 0, max = 200, default = 16, paths = ["spacing.chat_padding"] }]"##,
    );
    let report = check(&files(&out_of_range), Strictness::Install);
    assert!(!report.passed());
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("\"Padding\"")),
        "{:?}",
        report.errors
    );
}

#[test]
fn a_theme_with_ransom_names_offers_them_as_an_option() {
    let manifest = with_options(r##"type = { names = { style = "ransom" } }"##);
    let package = Package::parse(&manifest).unwrap();
    let option = &package.options[0];
    assert_eq!(option.id, super::super::options::RANSOM);
    let mut choices = super::super::options::Choices::new();
    assert!(
        package
            .resolve_with(Mode::Dark, &choices)
            .unwrap()
            .layout
            .names
            .is_some()
    );
    choices.insert(option.id.clone(), serde_json::Value::Bool(false));
    assert!(
        package
            .resolve_with(Mode::Dark, &choices)
            .unwrap()
            .layout
            .names
            .is_none()
    );
    let report = check(&files(&manifest), Strictness::Install);
    assert!(report.passed(), "{:?}", report.errors);
}

#[test]
fn a_readable_theme_passes() {
    let report = check(&files(PLUM), Strictness::Install);
    assert!(report.passed(), "{:?}", report.errors);
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("preview"))
    );
}

#[test]
fn display_type_for_reading_text_points_at_readable_text() {
    let plain = check(&files(PLUM), Strictness::Install);
    assert!(
        !plain
            .notes
            .iter()
            .any(|note| note.contains("Readable text")),
        "{:?}",
        plain.notes
    );
    let mut theme = files(&with_options(
        r#"[type]
names = { font = "fonts/HurtFraktur-Bold.ttf", style = "ransom" }
labels = { font = "fonts/Silkscreen-Regular.ttf" }
headings = { font = "fonts/PixelifySans.ttf" }"#,
    ));
    for font in [
        "fonts/HurtFraktur-Bold.ttf",
        "fonts/Silkscreen-Regular.ttf",
        "fonts/PixelifySans.ttf",
    ] {
        theme.files.insert(PathBuf::from(font), Vec::new());
    }
    let report = check(&theme, Strictness::Install);
    let note = report
        .notes
        .iter()
        .find(|note| note.contains("Readable text"))
        .expect("a note about display type");
    assert!(
        note.contains("names in blackletter (fonts/HurtFraktur-Bold.ttf)"),
        "{note}"
    );
    assert!(
        note.contains("labels in pixel (fonts/Silkscreen-Regular.ttf)"),
        "{note}"
    );
    assert!(note.contains("ransom"), "{note}");
    assert!(
        !note.contains("Pixelify"),
        "headings may keep a display face: {note}"
    );
    assert_eq!(display_face(Path::new("fonts/Geist.ttf"), &[]), None);
    assert_eq!(
        display_face(Path::new("PressStart2P.ttf"), &[]),
        Some("pixel")
    );
}

#[test]
fn unreadable_text_is_refused_with_the_token() {
    let report = check(
        &files(&PLUM.replace("#2a1a3a", "#d8d8d8")),
        Strictness::Install,
    );
    assert!(!report.passed());
    let reason = report.reason().unwrap();
    assert!(reason.starts_with("text on chat"), "{reason}");
    assert!(reason.contains("4.5:1"), "{reason}");
}

#[test]
fn a_content_name_colour_must_read_and_content_shows_in_the_cost() {
    let content = |colour: &str| {
        with_options(&format!(
            r#"content = {{ media = "mono", names = {{ colours = "theme", colour = "{colour}" }} }}"#
        ))
    };
    let report = check(&files(&content("#3a2a4a")), Strictness::Install);
    assert!(!report.passed());
    assert!(
        report
            .reason()
            .unwrap()
            .starts_with("content.names.colour on chat"),
        "{:?}",
        report.errors
    );
    let report = check(&files(&content("#f0e0ff")), Strictness::Install);
    assert!(report.passed(), "{:?}", report.errors);
    assert!(
        report
            .cost
            .text()
            .contains("content (if allowed): mono pictures, theme name colours"),
        "{}",
        report.cost.text()
    );
}

#[test]
fn every_stop_of_a_gradient_must_read() {
    let report = check(
        &files(&PLUM.replace("\"#2a1a3a\"", "\"linear(#1a1a1a, #f0f0f0)\"")),
        Strictness::Install,
    );
    assert!(!report.passed());
}

#[test]
fn a_dark_variant_needs_a_dark_base() {
    let report = check(
        &files(&PLUM.replace("\"yap\"", "\"sakura\"")),
        Strictness::Install,
    );
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("is a light theme")),
        "{:?}",
        report.errors
    );
    let report = check(
        &files(&PLUM.replace("\"yap\"", "\"neon\"")),
        Strictness::Install,
    );
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("isn't a theme Icebreak comes with"))
    );
}

#[test]
fn a_named_file_has_to_be_there() {
    let manifest = PLUM.replace(
        r##"colours = { chat = "#2a1a3a" }"##,
        r#"type = { body = { font = "fonts/Body.ttf" } }"#,
    );
    let report = check(&files(&manifest), Strictness::Install);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("isn't in the theme"))
    );
    let mut with = files(&manifest);
    with.files
        .insert("fonts/Body.ttf".into(), b"not a font".to_vec());
    let report = check(&with, Strictness::Install);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("isn't a font")),
        "{:?}",
        report.errors
    );
}

#[test]
fn the_marketplace_asks_for_more() {
    let report = check(&files(PLUM), Strictness::Marketplace);
    let errors = report.errors.join("\n");
    for expected in ["licence", "GitHub", "description", "preview"] {
        assert!(errors.contains(expected), "{expected} in {errors}");
    }
}

#[test]
fn only_github_repositories() {
    assert!(github("https://github.com/ada/vaporwave"));
    assert!(github("https://github.com/ada/vaporwave.git"));
    assert!(github("https://github.com/ada/vaporwave/"));
    assert!(!github("https://gitlab.com/ada/vaporwave"));
    assert!(!github("https://github.com.evil.example/ada/vaporwave"));
    assert!(!github("http://github.com/ada/vaporwave"));
    assert!(!github("https://github.com/ada"));
    assert!(!github("https://github.com/../x"));
}

#[test]
fn svgs_that_could_run_or_reach_out_are_refused() {
    let fine = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><defs><linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient></defs><rect width="10" height="10" fill="url(#g)"/></svg>"##;
    assert_eq!(check_svg(fine), Ok(()));
    for (svg, says) in [
        (
            r#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#,
            "<script>",
        ),
        (
            r#"<svg xmlns="http://www.w3.org/2000/svg" onload="x()"><rect width="1" height="1"/></svg>"#,
            "event handler",
        ),
        (
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"><image xlink:href="https://example.com/a.png"/></svg>"#,
            "links to",
        ),
        (
            r#"<svg xmlns="http://www.w3.org/2000/svg"><rect fill="url(https://example.com/x#g)" width="1" height="1"/></svg>"#,
            "outside",
        ),
        (
            r#"<svg xmlns="http://www.w3.org/2000/svg"><style>@import url(x.css);</style></svg>"#,
            "outside",
        ),
        (
            r#"<!DOCTYPE svg [<!ENTITY x "y">]><svg xmlns="http://www.w3.org/2000/svg"/>"#,
            "entities",
        ),
        (
            r#"<svg xmlns="http://www.w3.org/2000/svg"><foreignObject/></svg>"#,
            "foreignObject",
        ),
    ] {
        let error = check_svg(svg.as_bytes()).unwrap_err();
        assert!(error.contains(says), "{svg}: {error}");
    }
}
