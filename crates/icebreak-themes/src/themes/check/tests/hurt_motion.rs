use super::*;

/// Plum with Hurt's always-on motion, which Icebreak measured (see
/// `budget`), and `extra` fields beside it.
pub(super) fn hurt_motion(grain: u32, extra: &str) -> String {
    with_options(&format!(
        r##"animations = [
  {{ slot = "window", property = "tint", values = ["#9E263B00", "#9E263B0C", "#9E263B00"], period = 9000, easing = "ease-in-out", heavy = true }},
  {{ slot = "home", property = "rotation", values = [0, 360], period = 7200, easing = "linear" }},
  {{ slot = "unread", property = "opacity", values = [1, 0.55, 1], period = 2400 }},
  {{ slot = "mention", property = "scale", values = [1, 1.1, 1, 1, 1], period = 2400 }},
  {{ slot = "typing", property = "opacity", values = [1, 0.25], period = 800, steps = 2 }},
  {{ slot = "channel.name", property = "x", values = [0, 0, 0, 3, -2, 0], period = 5120, steps = 6, repeat = "once" }}
]
{extra}

[art]
overlays = [
  {{ kind = "flare", on = "chat", at = [0.72, 0.78], size = 900, colour = "#9E263B", opacity = 0.1, period = 9000 }},
  {{ kind = "vignette", colour = "#000000", opacity = 0.38 }},
  {{ kind = "grain", period = {grain}, opacity = 0.085 }}
]
particles = [{{ preset = "dust", on = "ambient", colours = ["#D8D5D622"], count = 14, rate = 1, size = 2, life = 9000 }}]"##
    ))
}

#[test]
pub(super) fn the_idle_estimate_matches_what_was_measured() {
    let package = Package::parse(&hurt_motion(180, "")).unwrap();
    let variant = package.resolve(Mode::Dark).unwrap();
    let pieces = budget::pieces(&variant);
    let cost = |what: &str| {
        pieces
            .iter()
            .find(|piece| piece.what.contains(what))
            .map(|piece| piece.cores)
            .unwrap_or_else(|| panic!("no {what} in {pieces:?}"))
    };
    let near = |what: &str, measured: f32| {
        let estimate = cost(what);
        assert!(
            (estimate - measured).abs() <= 0.06,
            "{what}: {estimate} against {measured} measured"
        );
    };
    // Grain redraws the window when it jumps, about 5 times a second at 180 ms.
    near("grain", 0.09);
    let fast = Package::parse(&hurt_motion(100, "")).unwrap();
    let fast = budget::pieces(&fast.resolve(Mode::Dark).unwrap());
    let grain = fast
        .iter()
        .find(|piece| piece.what.contains("grain"))
        .unwrap();
    assert!((grain.cores - 0.16).abs() <= 0.02, "{grain:?}");
    near("flare", 0.86);
    near("dust", 0.41);
    near("window tint", 0.28);
    near("home rotation", 0.24);
    // Alone, a pulse costs what a frame does: a spinning record alone
    // measured 0.20.
    near("unread", 0.2);
    // A blinking caret changes about once a second: next to nothing.
    assert!(cost("typing") < 0.01);
    // One pass and it rests: not always on.
    assert!(
        !pieces
            .iter()
            .any(|piece| piece.what.contains("channel.name"))
    );
    assert_eq!(pieces[0].what, "a flare 900 px across");
}

#[test]
pub(super) fn expensive_idle_motion_warns_with_a_fix_and_shows_in_the_cost() {
    let report = check(&files(&hurt_motion(100, "")), Strictness::Install);
    assert!(report.passed(), "{:?}", report.errors);
    let grain = report
        .warnings
        .iter()
        .find(|warning| warning.contains("grain"))
        .expect("a warning about the grain");
    assert!(
        grain.contains("grain period 100ms redraws the whole window 10 times a second: try ≥600ms, or a still grain"),
        "{grain}"
    );
    // Slower grain is under the budget.
    let slow = check(&files(&hurt_motion(600, "")), Strictness::Install);
    assert!(
        !slow
            .warnings
            .iter()
            .any(|warning| warning.contains("grain"))
    );
    assert!(
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("flare"))
    );
    assert!(report.cost.idle > 2.0, "{}", report.cost.idle);
    // Balanced holds the heavy tint and halves the rest.
    assert!(report.cost.idle_balanced < report.cost.idle / 2.0);
    let text = report.cost.text();
    assert!(text.contains("cores idle ("), "{text}");
    assert!(text.contains("more than the window can draw"), "{text}");
}

#[test]
pub(super) fn still_motion_costs_nothing_idle() {
    let report = check(&files(PLUM), Strictness::Install);
    assert_eq!(report.cost.idle, 0.0);
    assert!(!report.cost.text().contains("idle"));
    assert!(
        !report
            .warnings
            .iter()
            .any(|warning| warning.contains("idle cost"))
    );
    // Grain that doesn't change, and the vignette, cost nothing either.
    let package = Package::parse(&hurt_motion(0, "")).unwrap();
    let pieces = budget::pieces(&package.resolve(Mode::Dark).unwrap());
    assert!(!pieces.iter().any(|piece| piece.what.contains("grain")));
    assert!(!pieces.iter().any(|piece| piece.what.contains("vignette")));
}

#[test]
pub(super) fn small_motion_under_the_budget_doesnt_warn() {
    let manifest = with_options(
        r#"animations = [{ slot = "typing", property = "opacity", values = [1, 0.25], period = 800, steps = 2 }]"#,
    );
    let report = check(&files(&manifest), Strictness::Install);
    assert!(report.cost.idle > 0.0 && report.cost.idle < budget::WARN_CORES);
    assert!(
        !report
            .warnings
            .iter()
            .any(|warning| warning.contains("idle cost"))
    );
}

#[test]
pub(super) fn many_small_pieces_warn_together() {
    let slots = ["home", "unread", "mention", "own.avatar"];
    let animations: Vec<String> = slots
        .iter()
        .map(|slot| {
            format!(
                r#"{{ slot = "{slot}", property = "opacity", values = [1, 0.5, 1], period = 100, steps = 60 }}"#
            )
        })
        .collect();
    let manifest = with_options(&format!("animations = [{}]", animations.join(", ")));
    let report = check(&files(&manifest), Strictness::Install);
    let together: Vec<&String> = report
        .warnings
        .iter()
        .filter(|warning| warning.contains("idle cost"))
        .collect();
    assert_eq!(together.len(), 1, "{together:?}");
    assert!(together[0].contains("together"), "{}", together[0]);
}

#[test]
pub(super) fn a_stepped_window_flicker_is_priced_by_its_steps() {
    let flicker = |period: u32| {
        with_options(&format!(
            r##"animations = [{{ slot = "window", property = "tint", values = ["#00ff4100", "#00ff410a"], period = {period}, steps = 2 }}]"##
        ))
    };
    let idle = |period| {
        check(&files(&flicker(period)), Strictness::Install)
            .cost
            .idle
    };
    assert!(idle(120) > idle(2000));
    assert!(idle(120) <= 0.95 + f32::EPSILON);
}

#[test]
pub(super) fn an_older_themes_cursors_are_a_note_not_an_error() {
    let manifest = r##"theme_api = 1
id = "com.example.paws"
name = "Paws"
version = "1.0.0"
options = [{ id = "paw", label = "Paw", kind = "choice", default = "plain", choices = [{ value = "plain", label = "Plain" }, { value = "paw", label = "Paw", set = "paw" }] }]

[cursors]
default = { image = "cursors/arrow.png", hotspot = [1, 1] }

[sets.paw]
"cursors.default.image" = "cursors/paw.png"
"colours.accent" = "#7aa2ff"

[variants.dark]
base = "yap"
cursors = { pointer = { image = "cursors/paw.png", hotspot = [10, 2] } }
"##;
    let mut theme = files(manifest);
    theme.files.insert("cursors/arrow.png".into(), vec![0; 16]);
    let report = check(&theme, Strictness::Install);
    assert!(report.passed(), "{:?}", report.errors);
    let notes = report.notes.join("\n");
    assert!(
        notes.contains("\"cursors\": Icebreak doesn't use custom cursors"),
        "{notes}"
    );
    assert!(notes.contains("\"variants.dark.cursors\""), "{notes}");
    assert!(
        notes.contains("\"sets.paw\": its cursor changes are ignored"),
        "{notes}"
    );
    assert!(
        !report.cost.text().contains("cursor"),
        "{}",
        report.cost.text()
    );
    let package = report.package.unwrap();
    assert!(
        !package
            .files()
            .iter()
            .any(|path| path.starts_with("cursors")),
        "{:?}",
        package.files()
    );
}

#[test]
pub(super) fn unfocused_motion_is_read() {
    use crate::themes::package::Unfocused;
    let with = |value: &str| {
        Package::parse(&with_options(&format!(
            r#"motion = {{ unfocused = {value} }}"#
        )))
    };
    let shown = with(r#""still""#)
        .unwrap()
        .resolve(Mode::Dark)
        .unwrap()
        .motion
        .unfocused;
    assert_eq!(shown, Some(Unfocused::Still));
    assert_eq!(
        Package::parse(PLUM)
            .unwrap()
            .resolve(Mode::Dark)
            .unwrap()
            .motion
            .unfocused
            .unwrap_or_default(),
        Unfocused::Slow
    );
    assert!(
        with(r#""sometimes""#)
            .and_then(|package| package.resolve(Mode::Dark))
            .is_err()
    );
}

#[test]
pub(super) fn a_window_too_see_through_for_its_text_is_a_warning() {
    let warned = |amount: u32| {
        let theme = files(&with_options(&format!(
            r#"window = {{ see_through = {amount}, look = "frosted" }}"#
        )));
        let report = check(&theme, Strictness::Install);
        assert!(report.passed(), "{:?}", report.errors);
        report
            .warnings
            .iter()
            .any(|warning| warning.contains("of the desktop through"))
    };
    assert!(!warned(10));
    assert!(warned(60));
}
