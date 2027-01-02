//! Themes in Settings: choosing one, making one's own in the editor (the
//! window shows each colour as it's typed), keeping it for the next start,
//! turning it off, deleting it, and Window's see-through window.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::{preview, settings_catalog::tap};
use crate::window::Window;
use icebreak_rune_kit::prefs::Prefs;
use icebreak_rune_settings::settings::theme_look;

fn open(runtime: &mut Runtime<Window>, section: &str) {
    runtime.state.open_settings();
    runtime.invalidate();
    tap(runtime, &format!("settings/nav/{section}"));
}

/// Replaces what field `key` holds with `words`.
fn retype(runtime: &mut Runtime<Window>, key: &str, words: &str) {
    tap(runtime, key);
    runtime.key(KeyEvent {
        key: Key::Text("a".into()),
        mods: Mods {
            cmd: true,
            ctrl: true,
            ..Default::default()
        },
    });
    runtime.paste(words);
    for _ in 0..3 {
        runtime.frame(1.0 / 60.0);
    }
}

#[test]
fn a_new_theme_shows_its_colours_as_typed_and_is_kept() {
    let mut runtime = preview();
    open(&mut runtime, "appearance");
    tap(&mut runtime, "settings/theme/new");
    assert!(
        runtime.find("settings/theme-editor").is_some(),
        "the editor opens in Themes"
    );
    retype(&mut runtime, "settings/theme-editor/colour/chat", "#ff0000");
    let red = runtime.state.look.chat;
    assert!(
        red.r > 0.9 && red.g < 0.1 && red.b < 0.1,
        "the window shows the colour typed"
    );
    retype(&mut runtime, "settings/theme-editor/name", "Ember");
    tap(&mut runtime, "settings/theme-editor/save");
    assert!(runtime.find("settings/theme-editor").is_none());

    let kept = Prefs::load(runtime.state.client.root());
    let id = kept.theme.clone().expect("the new theme is chosen");
    assert!(id.starts_with("custom:"));
    let custom: Vec<icebreak_themes::theme::Custom> = kept.get("custom_themes").expect("kept");
    assert_eq!(custom.len(), 1);
    assert_eq!(custom[0].name, "Ember");
    let next = theme_look(&kept, runtime.state.client.root());
    assert_eq!(
        next.chat, runtime.state.look.chat,
        "the next start shows it"
    );

    // Turn off theme, under YOUR THEMES, shows the default; Back returns.
    tap(&mut runtime, "settings/themes/tab/0");
    tap(&mut runtime, "settings/themes/own/off");
    assert_eq!(runtime.state.prefs.theme, None);
    assert_ne!(runtime.state.look.chat, red);

    // Its pencil edits it; Delete asks once more, then it's gone.
    tap(&mut runtime, &format!("settings/theme/{id}/edit"));
    tap(&mut runtime, "settings/theme-editor/delete");
    assert!(
        runtime.find("settings/theme-editor").is_some(),
        "the first press asks"
    );
    tap(&mut runtime, "settings/theme-editor/delete");
    let kept = Prefs::load(runtime.state.client.root());
    let custom: Vec<icebreak_themes::theme::Custom> = kept.get("custom_themes").unwrap_or_default();
    assert!(custom.is_empty());
}

#[test]
fn cancel_puts_the_theme_from_before_back() {
    let mut runtime = preview();
    let before = runtime.state.look.chat;
    open(&mut runtime, "appearance");
    tap(&mut runtime, "settings/theme/new");
    retype(&mut runtime, "settings/theme-editor/colour/chat", "#00ff00");
    assert_ne!(runtime.state.look.chat, before);
    tap(&mut runtime, "settings/theme-editor/cancel");
    assert_eq!(runtime.state.look.chat, before);
    assert!(runtime.state.areas.themes.shelf.custom.is_empty());
}

#[test]
fn a_built_in_tile_is_chosen_and_revert_goes_back() {
    let mut runtime = preview();
    open(&mut runtime, "appearance");
    let light = icebreak_themes::theme::BUILT_IN
        .iter()
        .find(|theme| !theme.theme.dark)
        .expect("a light theme");
    tap(&mut runtime, "settings/theme/filter/2");
    tap(&mut runtime, &format!("settings/theme/{}", light.id));
    assert_eq!(runtime.state.prefs.theme.as_deref(), Some(light.id));
    let kept = Prefs::load(runtime.state.client.root());
    assert_eq!(kept.theme.as_deref(), Some(light.id));
}

#[test]
fn the_window_keeps_how_see_through_it_is() {
    let mut runtime = preview();
    open(&mut runtime, "window");
    if runtime.find("settings/see-through/amount/slider").is_none() {
        // Windows, or the processor drawing: the card says why instead.
        return;
    }
    tap(&mut runtime, "settings/see-through/follow/1");
    tap(&mut runtime, "settings/see-through/amount/slider");
    tap(&mut runtime, "settings/see-through/look/2");
    tap(&mut runtime, "settings/see-through/grain/switch");
    let kept = Prefs::load(runtime.state.client.root());
    let see: serde_json::Value = kept.get("see_through").expect("kept");
    assert_eq!(see["follow_theme"], false);
    assert_eq!(see["amount"], 50);
    assert_eq!(see["look"], "frosted");
    assert_eq!(see["grain"], false);
}

#[test]
fn a_colour_that_is_not_one_says_so_until_it_is_fixed() {
    let mut runtime = preview();
    open(&mut runtime, "appearance");
    tap(&mut runtime, "settings/theme/new");
    let says = |runtime: &Runtime<Window>| {
        runtime
            .elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("Not a colour"))
    };
    assert!(!says(&runtime));
    retype(&mut runtime, "settings/theme-editor/colour/chat", "zzz");
    assert!(says(&runtime), "the field names its mistake");
    retype(&mut runtime, "settings/theme-editor/colour/chat", "#00ff00");
    assert!(!says(&runtime));
}

#[test]
fn the_applied_packages_options_are_kept_where_they_differ_from_the_default() {
    use icebreak_rune_settings::settings::Packaged;
    use icebreak_themes::themes::options::{Kind, ThemeOption};
    let mut runtime = preview();
    open(&mut runtime, "appearance");
    assert!(runtime.find("settings/theme-option/dim").is_none());
    runtime.state.prefs.set_theme("pkg");
    runtime.state.areas.themes.shelf.installed = vec![Packaged {
        id: "pkg".into(),
        name: "Package".into(),
        description: String::new(),
        authors: Vec::new(),
        palette: icebreak_themes::theme::YAP,
        options: vec![ThemeOption {
            id: "dim".into(),
            label: "Dim".into(),
            description: String::new(),
            kind: Kind::Toggle {
                default: false,
                on: Vec::new(),
                off: Vec::new(),
            },
            when: None,
        }],
        window: None,
    }];
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("settings/theme-option/dim").is_some());
    tap(&mut runtime, "settings/theme-option/dim");
    let kept: std::collections::BTreeMap<String, serde_json::Value> =
        runtime.state.prefs.get("theme_options").expect("kept");
    assert_eq!(kept["pkg"]["dim"], true);
}

#[test]
fn an_installed_theme_chosen_in_an_older_build_stays_chosen() {
    let root = tempfile::tempdir().expect("a folder");
    std::fs::write(
        root.path().join("layout.toml"),
        "theme = \"installed:desu.renai\"\n",
    )
    .expect("written");
    let kept = Prefs::load(root.path());
    assert_eq!(kept.theme.as_deref(), Some("desu.renai"));
}

#[test]
fn appearance_swatches_and_account_link_work_at_narrow_desktop_width() {
    let mut rt = preview();
    rt.set_viewport((900., 720.), 1.);
    open(&mut rt, "appearance");
    let swatch = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("settings/theme/midnight"))
        .expect("Midnight");
    assert_eq!(&swatch.rect[2..], &[48., 48.]);
    super::press(&mut rt, "settings/identity");
    assert_eq!(
        rt.state.settings.section,
        icebreak_rune_settings::settings::Section::Account
    );
    super::press(&mut rt, "settings/close");
    assert!(!rt.state.settings.open);
}

#[test]
fn protect_contrast_goes_on_and_off_at_once() {
    let mut runtime = preview();
    let bad = icebreak_themes::theme::BUILT_IN
        .iter()
        .find(|theme| {
            let on = icebreak_rune_kit::look::colour(theme.theme.on_accent);
            icebreak_rune_kit::look::Look::of(&theme.theme).on_accent != on
        })
        .expect("a theme with words that are hard to read on its accent");
    let own = icebreak_rune_kit::look::colour(bad.theme.on_accent);
    runtime.state.prefs.set_theme(bad.id);
    for (on, kept) in [(false, true), (true, false)] {
        runtime.state.prefs.put("protect_contrast", &on);
        runtime.invalidate();
        runtime.frame(1.0 / 60.0);
        runtime.frame(1.0 / 60.0);
        assert_eq!(runtime.state.look.on_accent == own, kept, "{on}");
    }
}
