use super::*;

/// Checks a theme's files.
pub fn check(files: &Files, strictness: Strictness) -> Report {
    let mut report = Report::default();
    let package = match Package::parse(&files.manifest) {
        Ok(package) => package,
        Err(error) => {
            report.errors.push(error.0);
            return report;
        }
    };
    report.notes.clone_from(&package.notes);
    let mut resolved = Vec::new();
    for mode in package.modes() {
        match package.resolve(mode) {
            Ok(variant) => {
                match crate::theme::find(&variant.base) {
                    None => report.errors.push(format!(
                        "the {} variant's base \"{}\" isn't a theme Icebreak comes with",
                        mode.name(),
                        variant.base
                    )),
                    Some(base) if base.theme.dark != (mode == Mode::Dark) => {
                        report.errors.push(format!(
                            "the {} variant's base \"{}\" is a {} theme",
                            mode.name(),
                            variant.base,
                            if base.theme.dark { "dark" } else { "light" }
                        ));
                    }
                    Some(_) => {}
                }
                report.errors.extend(unreadable(&variant));
                let (errors, warnings) = art::readable(&variant, files);
                report.errors.extend(errors);
                report.warnings.extend(warnings);
                for sentence in unreadable_content(&variant) {
                    if !report.errors.contains(&sentence) {
                        report.errors.push(sentence);
                    }
                }
                report.warnings.extend(crowded(&variant));
                report.warnings.extend(see_through_text(&variant));
                for sentence in budget::warnings(&budget::pieces(&variant)) {
                    if !report.warnings.contains(&sentence) {
                        report.warnings.push(sentence);
                    }
                }
                for sentence in unreadable_layout(&variant) {
                    if !report.errors.contains(&sentence) {
                        report.errors.push(sentence);
                    }
                }
                resolved.push(variant);
            }
            Err(error) => report.errors.push(error.0),
        }
    }
    check_options(&package, files, &mut report);
    // Two names one letter case apart are one file on Windows and macOS.
    let mut seen: BTreeMap<String, PathBuf> = BTreeMap::new();
    for relative in package.files() {
        let folded = relative.to_string_lossy().to_lowercase();
        if let Some(known) = seen.get(&folded) {
            if *known != relative {
                report.errors.push(format!(
                    "{} and {} differ only in letter case, which Windows and macOS read as one file",
                    super::super::theme_path(known),
                    super::super::theme_path(&relative)
                ));
            }
        } else {
            seen.insert(folded, relative);
        }
    }
    // Each sound is decoded once, here, and its length kept for the slots
    // that name it.
    let mut sound_seconds: BTreeMap<PathBuf, f32> = BTreeMap::new();
    for relative in package.files() {
        let Some(bytes) = files.files.get(&relative) else {
            report.errors.push(format!(
                "{MANIFEST} names {}, which isn't in the theme",
                super::super::theme_path(&relative)
            ));
            continue;
        };
        let checked = if media::is_sound(&relative) {
            media::decode_sound(&relative, bytes).map(|samples| {
                sound_seconds.insert(relative.clone(), media::seconds(&samples));
            })
        } else {
            check_file(&relative, bytes)
        };
        if let Err(error) = checked {
            report
                .errors
                .push(format!("{}: {error}", super::super::theme_path(&relative)));
        }
    }
    for variant in &resolved {
        for (slot, choice) in &variant.sounds {
            for file in &choice.files {
                if let Some(seconds) = sound_seconds.get(file)
                    && *seconds > slot.longest() + 0.005
                {
                    let sentence = format!(
                        "{}: lasts {seconds:.1} s, and a {} sound lasts at most {} s",
                        super::super::theme_path(file),
                        slot.name(),
                        slot.longest()
                    );
                    if !report.errors.contains(&sentence) {
                        report.errors.push(sentence);
                    }
                }
            }
        }
    }
    if files.bytes() > MAX_THEME_BYTES {
        report.errors.push("a theme holds at most 24 MiB".into());
    }
    if strictness == Strictness::Marketplace {
        if package
            .license
            .as_deref()
            .is_none_or(|license| license.trim().is_empty())
        {
            report
                .errors
                .push("a listed theme names its licence in \"license\", such as OFL-1.1".into());
        }
        if files.licence.is_none() {
            report.errors.push(format!(
                "a listed theme ships its licence as {}",
                LICENCE_FILES.join(", ")
            ));
        }
        match package.source.as_deref() {
            Some(source) if github(source) => {}
            _ => report
                .errors
                .push("a listed theme names its public GitHub repository in \"source\"".into()),
        }
        if package.description.trim().is_empty() {
            report
                .errors
                .push("a listed theme says what it looks like in \"description\"".into());
        }
        if package.preview.is_empty() {
            report
                .errors
                .push("a listed theme shows at least one picture in \"preview\"".into());
        }
    } else if package.preview.is_empty() {
        report
            .warnings
            .push("no \"preview\": the marketplace needs at least one".into());
    }
    if let Some(based_on) = &package.based_on
        && !github(based_on)
    {
        report
            .warnings
            .push("\"based_on\" names a repository that isn't on GitHub".into());
    }
    if let Some(note) = display_type(&resolved, files) {
        report.notes.push(note);
    }
    report.cost = Cost::of(&resolved, files, &sound_seconds);
    report.package = Some(package);
    report
}

/// A theme's options, each moved one at a time from the defaults, which the
/// checks above cover: every field an option names has to be one this
/// Icebreak reads, what it sets has to be in range, and the text has to
/// stay readable, as for the theme itself.
pub(super) fn check_options(package: &Package, files: &Files, report: &mut Report) {
    let combinations = super::super::options::combinations(&package.options);
    if combinations.len() < 2 {
        return;
    }
    for mode in package.modes() {
        let mut stock_notes = Vec::new();
        if package
            .resolve_with_notes(
                mode,
                &super::super::options::Choices::new(),
                &mut stock_notes,
            )
            .is_err()
        {
            continue;
        }
        for (phrase, choices) in combinations.iter().skip(1) {
            let mut notes = Vec::new();
            let mut sentences = Vec::new();
            match package.resolve_with_notes(mode, choices, &mut notes) {
                Err(error) => sentences.push(error.0),
                Ok(variant) => {
                    for note in notes {
                        if !stock_notes.contains(&note) {
                            sentences.push(note.replace("; ignored", ""));
                        }
                    }
                    sentences.extend(unreadable(&variant));
                    sentences.extend(art::readable(&variant, files).0);
                    sentences.extend(unreadable_content(&variant));
                    sentences.extend(unreadable_layout(&variant));
                }
            }
            for sentence in sentences {
                // What the defaults already break is said once, above.
                if report.errors.contains(&sentence) {
                    continue;
                }
                let sentence = format!("{phrase} ({}): {sentence}", mode.name());
                if !report.errors.contains(&sentence) {
                    report.errors.push(sentence);
                }
            }
        }
    }
}

/// Words in family and file names that mark a blackletter face, compared
/// with spaces, `-` and `_` taken out. "Gothic" alone isn't one: it names
/// sans faces too.
pub(super) const BLACKLETTER: [&str; 9] = [
    "fraktur",
    "blackletter",
    "textura",
    "schwabacher",
    "rotunda",
    "oldenglish",
    "gotisch",
    "pirataone",
    "germaniaone",
];

/// Words that mark a pixel or bitmap face, compared as [`BLACKLETTER`] is.
pub(super) const PIXEL: [&str; 14] = [
    "pixel",
    "8bit",
    "bitmap",
    "silkscreen",
    "pressstart",
    "departuremono",
    "vt323",
    "dotgothic",
    "tiny5",
    "micro5",
    "jersey10",
    "m5x7",
    "m6x11",
    "monogram",
];

/// Whether a font is a display face some people find hard to read for long
/// text: `blackletter` or `pixel`, by its family names and its file's name.
pub fn display_face(path: &Path, bytes: &[u8]) -> Option<&'static str> {
    let squash = |text: &str| -> String {
        text.chars()
            .filter(|letter| !matches!(letter, ' ' | '-' | '_' | '.'))
            .flat_map(char::to_lowercase)
            .collect()
    };
    let mut names = vec![squash(
        &path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default(),
    )];
    if let Ok(Ok(families)) = std::panic::catch_unwind(|| {
        ttf_parser::Face::parse(bytes, 0).map(|face| {
            face.names()
                .into_iter()
                .filter(|name| {
                    matches!(
                        name.name_id,
                        ttf_parser::name_id::FAMILY | ttf_parser::name_id::TYPOGRAPHIC_FAMILY
                    )
                })
                .filter_map(|name| name.to_string())
                .collect::<Vec<_>>()
        })
    }) {
        names.extend(families.iter().map(|family| squash(family)));
    }
    let named = |words: &[&str]| {
        names
            .iter()
            .any(|name| words.iter().any(|word| name.contains(word)))
    };
    if named(&BLACKLETTER) {
        Some("blackletter")
    } else if named(&PIXEL) {
        Some("pixel")
    } else {
        None
    }
}

/// A note for a theme that draws reading text in a display face: blackletter
/// or pixel faces for messages, names, labels or code, or ransom names. The
/// person can turn on Settings → Appearance → Readable text for any theme.
pub(super) fn display_type(resolved: &[Resolved], files: &Files) -> Option<String> {
    use super::super::package::Role;
    let mut found: Vec<String> = Vec::new();
    let mut add = |sentence: String| {
        if !found.contains(&sentence) {
            found.push(sentence);
        }
    };
    for variant in resolved {
        for role in [Role::Body, Role::Names, Role::Labels, Role::Code] {
            let Some(font) = variant.types.get(&role).and_then(|kind| kind.font.as_ref()) else {
                continue;
            };
            let Some(bytes) = files.files.get(font) else {
                continue;
            };
            if let Some(face) = display_face(font, bytes) {
                add(format!(
                    "{} in {face} ({})",
                    role.name(),
                    super::super::theme_path(font)
                ));
            }
        }
        if variant.layout.names.is_some() {
            add("names cut as ransom letters".to_owned());
        }
    }
    (!found.is_empty()).then(|| {
        format!(
            "display type for reading text: {}. Some people find it hard to read; \
             Settings → Appearance → Readable text keeps the theme and draws messages, \
             names and labels in Icebreak's own font, without text effects",
            found.join(", ")
        )
    })
}

/// Whether a repository address is a public GitHub repository's, which is
/// where themes come from for now.
pub fn github(source: &str) -> bool {
    let Some(rest) = source.trim().strip_prefix("https://github.com/") else {
        return false;
    };
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    let mut parts = rest.split('/');
    let fine = |part: Option<&str>| {
        part.is_some_and(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        })
    };
    fine(parts.next()) && fine(parts.next())
}

/// A `window` layer that lets so much of the desktop through that the text
/// on the conversation's ground could read under 4.5:1 over a white desktop
/// (a black one, on a light theme): a warning, as the person's desktop may
/// be darker and a blur or frost helps, but review asks about it.
pub fn see_through_text(variant: &Resolved) -> Vec<String> {
    let Some(window) = variant.window.filter(|window| window.amount > 0) else {
        return Vec::new();
    };
    let shown = |token: &str| {
        variant
            .paint(token)
            .map(Paint::colours)
            .or_else(|| base_colour(&variant.base, token).map(|colour| vec![colour]))
    };
    let (Some(fronts), Some(backs)) = (shown("text"), shown("chat")) else {
        return Vec::new();
    };
    let worst = fronts
        .iter()
        .flat_map(|front| {
            backs.iter().map(move |back| {
                let ground = super::super::window::worst_ground(*back, variant.dark, window.amount);
                contrast(*front, ground)
            })
        })
        .fold(f64::INFINITY, f64::min);
    if worst >= READABLE - 0.005 {
        return Vec::new();
    }
    vec![format!(
        "the {} variant's window lets {}% of the desktop through, and text on chat could fall to {worst:.1}:1 over a {} desktop; a lower see_through keeps it readable, and a blurred or frosted look helps",
        if variant.dark { "dark" } else { "light" },
        window.amount,
        if variant.dark { "white" } else { "black" },
    )]
}

/// Every pair of a text colour and a surface it's drawn on that would read
/// under 4.5:1, each as a sentence naming the token. A pair the base already
/// draws lower keeps the base's own contrast as its bar.
pub fn unreadable(variant: &Resolved) -> Vec<String> {
    // A colour the theme leaves, as it shows: the base's, or for a colour
    // only themes set, what it follows.
    fn shown_in(variant: &Resolved, token: &str) -> Option<Vec<u32>> {
        variant
            .paint(token)
            .map(Paint::colours)
            .or_else(|| base_colour(&variant.base, token).map(|colour| vec![colour]))
            .or_else(|| follows(token).and_then(|follow| shown_in(variant, follow)))
    }
    let own_colour = |token: &str| {
        base_colour(&variant.base, token)
            .or_else(|| follows(token).and_then(|follow| base_colour(&variant.base, follow)))
    };
    let shown = |token: &str| shown_in(variant, token);
    // Whether the theme changes what a token shows, itself or through what it
    // follows.
    fn changed(variant: &Resolved, token: &str) -> bool {
        variant.paint(token).is_some()
            || follows(token).is_some_and(|follow| changed(variant, follow))
    }
    let mut refused = Vec::new();
    for (text, surfaces) in TEXT_ON {
        for surface in surfaces.iter().copied() {
            if !changed(variant, text) && !changed(variant, surface) {
                continue;
            }
            // A see-through member list shows the conversation's ground and
            // art: `art::readable` checks its text over what shows.
            if surface == "members" && art::see_through(variant, surface) {
                continue;
            }
            let (Some(fronts), Some(backs)) = (shown(text), shown(surface)) else {
                continue;
            };
            let own = own_colour(text)
                .zip(own_colour(surface))
                .map_or(READABLE, |(front, back)| contrast(front, back));
            let needed = READABLE.min(own) - 0.005;
            let worst = fronts
                .iter()
                .flat_map(|front| backs.iter().map(move |back| contrast(*front, *back)))
                .fold(f64::INFINITY, f64::min);
            if worst < needed {
                let sentence = format!(
                    "{text} on {surface} contrasts {worst:.1}:1, under {:.1}:1; text has to stay readable",
                    needed + 0.005
                );
                if !refused.contains(&sentence) {
                    refused.push(sentence);
                }
            }
        }
    }
    refused
}
