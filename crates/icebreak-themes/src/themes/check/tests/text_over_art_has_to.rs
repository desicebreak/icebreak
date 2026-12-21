use super::*;

#[test]
pub(super) fn text_over_art_has_to_read() {
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(8, 8, image::Rgba([240, 240, 240, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let theme = |opacity: f32| {
        let manifest = PLUM.replace(
            r##"colours = { chat = "#2a1a3a" }"##,
            &format!(
                r##"art = {{ surfaces = {{ chat = {{ image = "art/white.png", opacity = {opacity} }} }} }}"##
            ),
        );
        let mut files = files(&manifest);
        files
            .files
            .insert(PathBuf::from("art/white.png"), png.clone());
        check(&files, Strictness::Install)
    };
    // A faint wash over the chat reads; a white picture under white text doesn't.
    assert!(theme(0.05).passed(), "{:?}", theme(0.05).errors);
    let refused = theme(0.9);
    assert!(
        refused
            .errors
            .iter()
            .any(|error| error.contains("text on the chat art")),
        "{:?}",
        refused.errors
    );
    assert!(
        theme(0.05).cost.text().contains("1 art layer"),
        "{}",
        theme(0.05).cost.text()
    );
}

#[test]
pub(super) fn a_named_picture_has_to_be_there() {
    let manifest = PLUM.replace(
        r##"colours = { chat = "#2a1a3a" }"##,
        r##"art = { surfaces = { window = { image = "art/sky.jpg" } } }"##,
    );
    let report = check(&files(&manifest), Strictness::Install);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("art/sky.jpg, which isn't in the theme")),
        "{:?}",
        report.errors
    );
}

#[test]
pub(super) fn pictures_are_checked_by_decoding() {
    let mut png = Vec::new();
    image::RgbaImage::new(4, 4)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    assert_eq!(check_image(&png), Ok(()));
    assert!(check_image(b"GIF89a....").is_err());
    assert!(check_image(&png[..20]).is_err());
}

#[test]
pub(super) fn gradient_bubbles_and_a_see_through_member_list_are_checked() {
    let with = |layers: &str| PLUM.replace(r##"colours = { chat = "#2a1a3a" }"##, layers);
    // Each stop of a gradient bubble holds the text on it.
    let report = check(
        &files(&with(
            r##"layout = { messages = "bubbles", bubbles = { own = "linear(#1a1a40, #ffffff)", own_text = "#ffffff" } }"##,
        )),
        Strictness::Install,
    );
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("layout.bubbles.own_text on layout.bubbles.own")),
        "{:?}",
        report.errors
    );
    let report = check(
        &files(&with(
            r##"layout = { messages = "bubbles", bubbles = { own = { ground = "linear(#101030, #202050)", art = { texture = "grain" } }, own_text = "#ffffff" } }"##,
        )),
        Strictness::Install,
    );
    assert!(report.passed(), "{:?}", report.errors);
    assert!(
        report
            .cost
            .looks
            .iter()
            .any(|look| look.contains("1 picture on bubbles")),
        "{:?}",
        report.cost.looks
    );
    // A clear member list shows the conversation under it: light text
    // on a clear white ground reads over the dark chat.
    let report = check(
        &files(&with(
            r##"colours = { chat = "#2a1a3a", members = "#ffffff00" }"##,
        )),
        Strictness::Install,
    );
    assert!(report.passed(), "{:?}", report.errors);
    // But not over a light one.
    let report = check(
        &files(&with(
            r##"colours = { chat = "#f0f0f0", members = "#ffffff00" }"##,
        )),
        Strictness::Install,
    );
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("on the members art")),
        "{:?}",
        report.errors
    );
}

#[test]
pub(super) fn bubbles_and_cards_have_to_read() {
    let with = |layout: &str| {
        PLUM.replace(
            r##"colours = { chat = "#2a1a3a" }"##,
            &format!(r#"layout = {layout}"#),
        )
    };
    // Yap's on-accent on its accent, and text on raised, read.
    let report = check(
        &files(&with(r#"{ messages = "bubbles" }"#)),
        Strictness::Install,
    );
    assert!(report.passed(), "{:?}", report.errors);
    let report = check(
        &files(&with(
            r##"{ messages = "bubbles", bubbles = { own = "#ffffff", own_text = "#eeeeee" } }"##,
        )),
        Strictness::Install,
    );
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("layout.bubbles.own_text on layout.bubbles.own")),
        "{:?}",
        report.errors
    );
    let report = check(
        &files(&with(r##"{ bubbles = { other = "#e0e0e0" } }"##)),
        Strictness::Install,
    );
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("text on layout.bubbles.other")),
        "{:?}",
        report.errors
    );
    let report = check(
        &files(&with(
            r##"{ messages = "cards", cards = { ground = "#dddddd" } }"##,
        )),
        Strictness::Install,
    );
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("layout.cards.ground")),
        "{:?}",
        report.errors
    );
    // The hover bar's ground carries its "Delete for everyone?".
    let report = check(
        &files(&PLUM.replace(
            r##"colours = { chat = "#2a1a3a" }"##,
            r##"colours = { actions = "#e8e8e8" }"##,
        )),
        Strictness::Install,
    );
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("text on actions")),
        "{:?}",
        report.errors
    );
    // Outline colours are decoration.
    let report = check(
        &files(&PLUM.replace(
            r##"colours = { chat = "#2a1a3a" }"##,
            r##"shape = { borders = { card = { style = "dashed", colour = "#1e1f24" } } }"##,
        )),
        Strictness::Install,
    );
    assert!(report.passed(), "{:?}", report.errors);
}

#[test]
pub(super) fn a_gel_keeps_its_gloss_off_the_text() {
    let with = |layout: &str| {
        PLUM.replace(
            r##"colours = { chat = "#2a1a3a" }"##,
            &format!(r#"layout = {layout}"#),
        )
    };
    let gel = |gloss: &str, padding: &str| {
        with(&format!(
            r##"{{ messages = "bubbles", bubbles = {{ {padding} own = {{ ground = "linear(#0c4cc0, #0a3f9e)", gloss = {gloss} }}, own_text = "#ffffff" }} }}"##
        ))
    };
    let refused = |report: &Report| {
        report
            .errors
            .iter()
            .any(|error| error.contains("layout.bubbles.own_text on layout.bubbles.own.gloss"))
    };
    // White text on deep blue reads; a bright gloss over its first
    // line doesn't.
    let report = check(
        &files(&gel(r#"{ from = 0.7, to = 0.3, max = 30 }"#, "")),
        Strictness::Install,
    );
    assert!(refused(&report), "{:?}", report.errors);
    // The same gloss, ending above the text, reads.
    let report = check(
        &files(&gel(
            r#"{ from = 0.7, to = 0.3, max = 8, inset = 1 }"#,
            r#"padding = [12, 10],"#,
        )),
        Strictness::Install,
    );
    assert!(report.passed(), "{:?}", report.errors);
    // So does a faint one that fades as it reaches the text.
    let report = check(
        &files(&gel(
            r#"{ from = 0.35, to = 0.0, max = 20 }"#,
            r#"padding = [12, 10],"#,
        )),
        Strictness::Install,
    );
    assert!(report.passed(), "{:?}", report.errors);
    // A glow is held to the last line the same way.
    let report = check(
        &files(&with(
            r##"{ messages = "bubbles", bubbles = { own = { ground = "#0c4cc0", glow = { colour = "#ffffff", height = 30 } }, own_text = "#ffffff" } }"##,
        )),
        Strictness::Install,
    );
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("layout.bubbles.own.glow")),
        "{:?}",
        report.errors
    );
}

#[test]
pub(super) fn ransom_fonts_are_named_files_and_parsed() {
    let manifest = PLUM.replace(
        r##"colours = { chat = "#2a1a3a" }"##,
        r#"type = { names = { style = "ransom", fonts = ["a.ttf", "b.otf"] } }"#,
    );
    let mut theme = files(&manifest);
    let report = check(&theme, Strictness::Install);
    assert!(
        report.errors.iter().any(|error| error.contains("a.ttf")),
        "{:?}",
        report.errors
    );
    theme.files.insert("a.ttf".into(), b"not a font".to_vec());
    theme.files.insert("b.otf".into(), b"not a font".to_vec());
    let report = check(&theme, Strictness::Install);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.starts_with("a.ttf: ")),
        "{:?}",
        report.errors
    );
}

#[test]
pub(super) fn the_cost_names_the_chrome() {
    let manifest = PLUM.replace(
        r##"colours = { chat = "#2a1a3a" }"##,
        r#"chrome = { rail = { mode = "text" }, hide = ["member-avatars"], composer = { prompt = "$" } }"#,
    );
    let report = check(&files(&manifest), Strictness::Install);
    assert!(report.passed(), "{:?}", report.errors);
    let text = report.cost.text();
    assert!(
        text.contains("chrome: no member-avatars, text rail, prompt"),
        "{text}"
    );
    let broken = PLUM.replace(
        r##"colours = { chat = "#2a1a3a" }"##,
        r#"chrome = { labels = { new = "{server}" } }"#,
    );
    assert!(!check(&files(&broken), Strictness::Install).passed());
}

#[test]
pub(super) fn the_cost_names_the_layout() {
    let manifest = PLUM.replace(
        r##"colours = { chat = "#2a1a3a" }"##,
        "layout = { messages = \"irc\", rail = \"top\" }\ntype = { names = { style = \"ransom\" } }",
    );
    let report = check(&files(&manifest), Strictness::Install);
    assert!(report.passed(), "{:?}", report.errors);
    let text = report.cost.text();
    assert!(
        text.contains("layout: irc, rail top, ransom names"),
        "{text}"
    );
    assert!(
        !check(&files(PLUM), Strictness::Install)
            .cost
            .text()
            .contains("layout")
    );
}

#[test]
pub(super) fn the_cost_counts_fonts_and_animations() {
    let manifest = PLUM.replace(
        r##"colours = { chat = "#2a1a3a" }"##,
        r#"animations = [
  { slot = "window", property = "opacity", values = [0, 0.04], period = 100, steps = 2 },
  { slot = "unread", property = "scale", values = [1, 1.1], period = 1000 }
]"#,
    );
    let report = check(&files(&manifest), Strictness::Install);
    assert_eq!(report.cost.animations, 2);
    assert_eq!(report.cost.heavy, 1);
    assert!(
        report.cost.text().contains("2 animations (1 heavy)"),
        "{}",
        report.cost.text()
    );
}

/// A mono 16-bit 48 kHz WAV of `seconds` of a tone.
pub(super) fn tone(seconds: f32) -> Vec<u8> {
    let data: Vec<u8> = (0..(seconds * 48_000.0) as usize)
        .flat_map(|index| {
            let value = (std::f32::consts::TAU * 440.0 * index as f32 / 48_000.0).sin();
            ((value * 9_000.0) as i16).to_le_bytes()
        })
        .collect();
    let mut file = b"RIFF".to_vec();
    file.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    file.extend_from_slice(&48_000u32.to_le_bytes());
    file.extend_from_slice(&96_000u32.to_le_bytes());
    file.extend_from_slice(b"\x02\0\x10\0data");
    file.extend_from_slice(&(data.len() as u32).to_le_bytes());
    file.extend_from_slice(&data);
    file
}

#[test]
pub(super) fn a_long_description_fails_the_check_naming_its_length() {
    let long = "x".repeat(301);
    let manifest = format!(
        "theme_api = 1\nid = \"com.example.long\"\nname = \"Long\"\nversion = \"1.0.0\"\ndescription = \"{long}\"\n\n[variants.dark]\nbase = \"yap\"\n"
    );
    let files = Files {
        manifest,
        ..Files::default()
    };
    let report = check(&files, Strictness::Install);
    let reason = report
        .reason()
        .expect("a description over 300 characters fails");
    assert!(reason.contains("301 characters"), "{reason}");
    assert!(reason.contains("at most 300"), "{reason}");
}

#[test]
pub(super) fn sounds_are_decoded_and_held_to_their_slots_length() {
    let manifest = r##"theme_api = 1
id = "com.example.pops"
name = "Pops"
version = "1.0.0"

[sounds]
hover = "sounds/short.wav"
join = "sounds/long.wav"

[icons]
hash = "icons/hash.svg"

[variants.dark]
base = "yap"
"##;
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M4 4h16v16H4z"/></svg>"#;
    let mut theme = files(manifest);
    theme.files.insert("sounds/short.wav".into(), tone(0.1));
    theme.files.insert("sounds/long.wav".into(), tone(2.0));
    theme.files.insert("icons/hash.svg".into(), svg.to_vec());
    let report = check(&theme, Strictness::Install);
    assert!(report.passed(), "{:?}", report.errors);
    assert_eq!((report.cost.sounds, report.cost.icons), (2, 1));
    // Decoded, 48 kHz stereo 16-bit: 2.1 s is about 0.4 MB.
    assert!(
        (380_000..420_000).contains(&report.cost.memory),
        "{}",
        report.cost.memory
    );
    assert!(
        report.cost.text().contains("2 sounds · 1 icon"),
        "{}",
        report.cost.text()
    );

    // A blip slot takes no long sound, and a broken file is refused.
    let mut theme = files(&manifest.replace(
        "hover = \"sounds/short.wav\"",
        "hover = \"sounds/long.wav\"",
    ));
    theme.files.insert("sounds/long.wav".into(), tone(2.0));
    theme.files.insert("icons/hash.svg".into(), svg.to_vec());
    let report = check(&theme, Strictness::Install);
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.contains("a hover sound lasts at most 1.5 s")),
        "{:?}",
        report.errors
    );
    theme
        .files
        .insert("sounds/long.wav".into(), b"RIFF nonsense".to_vec());
    let report = check(&theme, Strictness::Install);
    assert!(
        report.errors.iter().any(|error| error.contains("WAV")),
        "{:?}",
        report.errors
    );
}
