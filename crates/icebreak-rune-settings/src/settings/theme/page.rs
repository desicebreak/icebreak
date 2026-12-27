//! Themes: what themes are, then a tab each for those installed, the
//! Marketplace, adding one from its address, and making one's own. Rune
//! draws an installed package's colours; its art, fonts, sounds and motion
//! aren't drawn. A package can be tried for 30 seconds: the
//! window goes back to the theme before unless Keep is pressed.

use std::time::{Duration, Instant};

use icebreak_text::i18n::tr;
use icebreak_themes::themes::Performance;
use rune::{El, Tx, WakeKey, col, el, row, text};

use super::{
    super::{
        catalog::{Card, Key, Tab},
        desktop::flag_switch,
        form,
    },
    Packaged,
};
pub use icebreak_rune_kit::ui::settings::Trial;
use icebreak_rune_kit::{
    look::{Look, type_},
    sheet,
    widgets::{Kind, small_button},
    window::Window,
};

const TRIAL: WakeKey = WakeKey::new(0x0074_7269_616c);
const TRIAL_FOR: Duration = Duration::from_secs(30);

const TABS: [Tab; 4] = [
    Tab::Installed,
    Tab::Marketplace,
    Tab::AddFromUrl,
    Tab::Create,
];

pub(in crate::settings) fn page(w: &Window) -> El {
    let ui = &w.areas.themes;
    let mut top = sheet::over().child(form::note_flush(
        w,
        tr(
            "Themes restyle Icebreak: its colours, fonts, shapes, art and sounds. A theme is data, never code, and you see what one changes before it's installed.",
        ),
    ));
    let tab = if ui.editor.is_some() {
        Tab::Create
    } else {
        ui.tab
    };
    top = top.child(form::choice_wide(
        w,
        "settings/themes/tab",
        &[
            tr("Installed"),
            tr("Marketplace"),
            tr("Add from URL"),
            tr("Create"),
        ],
        TABS.iter().position(|at| *at == tab),
        |w, at| {
            super::editor::cancel(w);
            w.areas.themes.tab = TABS[at];
        },
    ));
    if let Some(trial) = &ui.trial {
        top = top.child(trial_banner(w, trial));
    }
    if let Some(note) = super::appearance::note(w) {
        top = top.child(note);
    }
    let page = col().w_full().gap(16.0).child(top);
    if let Some(editor) = &ui.editor {
        return page.child(super::editor::view(w, editor));
    }
    match tab {
        Tab::Installed => page.children(installed_tab(w)),
        Tab::Create => page.child(create_tab(w)),
        Tab::Marketplace | Tab::AddFromUrl => {
            page.child(form::note_flush(w, tr("Not available yet.")))
        }
    }
}

/// Installed: a notice while there's none, the packages, those that
/// couldn't be opened, the person's own, and how much of a theme runs.
fn installed_tab(w: &Window) -> Vec<El> {
    let shelf = &w.areas.themes.shelf;
    let mut out = vec![];
    if shelf.installed.is_empty() && shelf.custom.is_empty() && shelf.refused.is_empty() {
        out.push(notice(
            w,
            tr("No themes yet"),
            tr("Find one in the Marketplace, add one from its GitHub repository, or make your own in Create."),
            vec![
                tab_button(w, "settings/themes/browse", tr("Browse the Marketplace"), Tab::Marketplace),
                tab_button(w, "settings/themes/add", tr("Add from URL"), Tab::AddFromUrl),
                tab_button(w, "settings/themes/create", tr("Create"), Tab::Create),
            ],
        ));
    }
    if !shelf.installed.is_empty() {
        let mut rows = Vec::new();
        if let Some(name) = super::previous(w).and_then(|id| shelf.name(&id).map(str::to_owned)) {
            rows.push(row().w_full().px(12.0).py(6.0).child(small_button(
                &w.look,
                "settings/themes/back",
                icebreak_text::i18n::fill(tr("Back to {}"), &[&name]),
                Kind::Plain,
                super::revert,
            )));
        }
        rows.extend(
            shelf
                .installed
                .iter()
                .map(|package| package_row(w, package)),
        );
        out.push(form::titled(w, tr("Installed"), rows));
    }
    if !shelf.refused.is_empty() {
        let mut rows = vec![form::note(
            w,
            tr("They stay installed, but Icebreak won't use files it can't check."),
        )];
        for (id, why) in &shelf.refused {
            rows.push(form::line_row(
                w,
                &format!("settings/themes/refused/{id}"),
                id,
                why,
                None,
            ));
        }
        out.push(form::titled(w, tr("THEMES THAT COULDN'T BE OPENED"), rows));
    }
    if !shelf.custom.is_empty() {
        out.push(own_themes(w));
    }
    out.push(motion_card(w));
    out
}

fn tab_button(w: &Window, key: &str, label: &str, tab: Tab) -> El {
    small_button(&w.look, key, label, Kind::Plain, move |w| {
        w.areas.themes.tab = tab;
    })
}

/// A notice: its title, what it says and its buttons.
fn notice(w: &Window, title: &str, said: &str, buttons: Vec<El>) -> El {
    let look = &w.look;
    let mut line = row().gap(8.0).flex_wrap();
    for button in buttons {
        line = line.child(button);
    }
    col()
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .radius(8.0)
        .fill(look.raised)
        .child(text(title).font(type_::NAME).color(look.text))
        .child(
            text(said)
                .font(type_::ROW)
                .color(look.secondary)
                .w_full()
                .wrap(),
        )
        .child(line)
}

/// An installed package: its colours, name, byline and what it says, and
/// Apply, Try or Turn off theme; Keep while it's on trial.
fn package_row(w: &Window, package: &Packaged) -> El {
    let look = &w.look;
    let sample = Look::of(&package.palette);
    let id = package.id.clone();
    let trying = w
        .areas
        .themes
        .trial
        .as_ref()
        .is_some_and(|trial| trial.id == package.id);
    let applied = !trying && w.prefs.theme.as_deref() == Some(package.id.as_str());
    let mut about = col().grow(1.0).min_w(0.0).gap(2.0).child(
        text(package.name.as_str())
            .font(type_::NAME)
            .color(look.text)
            .truncate(),
    );
    if !package.authors.is_empty() {
        about = about.child(
            text(format!("by {}", package.authors.join(", ")))
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    if !package.description.is_empty() {
        about = about.child(
            text(package.description.as_str())
                .font(type_::SMALL)
                .color(look.secondary)
                .w_full()
                .wrap(),
        );
    }
    let key = format!("settings/themes/package/{}", package.id);
    let mut actions = row().gap(6.0).items_center();
    if trying {
        actions = actions.child(small_button(
            look,
            format!("{key}/keep"),
            tr("Keep"),
            Kind::Primary,
            keep,
        ));
    } else if applied {
        actions = actions.child(small_button(
            look,
            format!("{key}/off"),
            tr("Turn off theme"),
            Kind::Plain,
            super::turn_off,
        ));
    } else {
        let tried = id.clone();
        actions = actions
            .child(small_button(
                look,
                format!("{key}/try"),
                tr("Try for 30 seconds"),
                Kind::Plain,
                move |w| {
                    try_on(w, &tried);
                },
            ))
            .child(small_button(
                look,
                format!("{key}/apply"),
                tr("Apply"),
                Kind::Primary,
                move |w| {
                    w.areas.themes.trial = None;
                    super::choose(w, &id);
                },
            ));
    }
    row()
        .key(key)
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(12.0)
        .items_center()
        .child(
            row()
                .size(48.0, 36.0)
                .radius(6.0)
                .fill(sample.chat)
                .border(1.0, look.line)
                .child(el().w(10.0).h_full().fill(sample.rail))
                .child(el().w(14.0).h_full().fill(sample.sidebar))
                .child(el().size(8.0, 8.0).radius(4.0).fill(sample.accent)),
        )
        .child(about)
        .child(actions)
}

/// YOUR THEMES with Turn off theme while one of them shows, and their
/// tiles.
fn own_themes(w: &Window) -> El {
    let look = &w.look;
    let shelf = &w.areas.themes.shelf;
    let own_shown = shelf
        .custom
        .iter()
        .any(|custom| w.prefs.theme.as_deref() == Some(custom.id.as_str()));
    let mut head = row().w_full().gap(8.0).items_center().child(
        text(tr("YOUR THEMES"))
            .font(type_::HEADING)
            .color(look.muted)
            .grow(1.0),
    );
    if own_shown {
        head = head.child(small_button(
            look,
            "settings/themes/own/off",
            tr("Turn off theme"),
            Kind::Plain,
            super::turn_off,
        ));
    }
    head = head.child(small_button(
        look,
        "settings/themes/own/new",
        tr("New theme"),
        Kind::Plain,
        super::editor::new_theme,
    ));
    col().w_full().gap(8.0).child(head).child(tiles(w))
}

fn tiles(w: &Window) -> El {
    let mut grid = row().w_full().gap(10.0).flex_wrap();
    for custom in &w.areas.themes.shelf.custom {
        grid = grid.child(super::appearance::tile(
            w,
            &custom.id,
            &custom.name,
            &custom.theme,
            true,
        ));
    }
    grid
}

/// Create: what it does and New theme, then the person's own to edit.
fn create_tab(w: &Window) -> El {
    let mut out = col().w_full().gap(20.0).child(notice(
        w,
        tr("Make a theme of your own"),
        tr("Pick a colour or a picture and Icebreak works out the rest, keeping text readable. Then shape it: message style, corners, fonts, glass. It's saved with your themes, and Export makes it a package you can share."),
        vec![small_button(
            &w.look,
            "settings/themes/create/new",
            tr("New theme"),
            Kind::Primary,
            super::editor::new_theme,
        )],
    ));
    if !w.areas.themes.shelf.custom.is_empty() {
        out = out.child(
            col()
                .w_full()
                .gap(8.0)
                .child(
                    text(tr("YOUR THEMES"))
                        .font(type_::HEADING)
                        .color(w.look.muted),
                )
                .child(form::note_flush(
                    w,
                    tr("Click one to show it, or its pencil to edit it."),
                ))
                .child(tiles(w)),
        );
    }
    out
}

/// How much of an installed theme runs, and its motion.
fn motion_card(w: &Window) -> El {
    let performance = w
        .prefs
        .get::<Performance>("theme_performance")
        .unwrap_or_default();
    let at = Performance::ALL
        .iter()
        .position(|p| *p == performance)
        .unwrap_or(1);
    let said = match at {
        0 => tr("Everything an installed theme has: every animation, at the rate it asks for."),
        1 => tr(
            "Heavy animations stay still, the rest run at up to 30 frames a second and pause while Icebreak isn't focused.",
        ),
        _ => tr("Colours, fonts, shapes and spacing only: no theme animation, effect or motion."),
    };
    let names = Performance::ALL.map(Performance::name);
    let rows = vec![
        form::setting_with(
            w,
            "settings/theme-performance",
            Key::ThemePerformance,
            form::Words {
                hint: Some(said),
                more: None,
            },
            Some(form::choice(
                w,
                "settings/theme-performance",
                &names,
                Some(at),
                |w, at| {
                    w.prefs.put("theme_performance", &Performance::ALL[at]);
                },
            )),
            None,
        ),
        flag_switch(w, "settings/theme-reduce-motion", Key::ThemeReduceMotion),
        flag_switch(w, "settings/theme-transitions", Key::ThemeTransitions),
    ];
    form::card(w, Card::ThemeMotion, rows)
}

/// Shows installed package `id` for 30 seconds without keeping it.
fn try_on(w: &mut Window, id: &str) {
    let Some(package) = w
        .areas
        .themes
        .shelf
        .installed
        .iter()
        .find(|package| package.id == id)
    else {
        return;
    };
    let before = w
        .areas
        .themes
        .trial
        .take()
        .map_or(w.look, |trial| trial.before);
    w.areas.themes.trial = Some(Trial {
        id: package.id.clone(),
        name: package.name.clone(),
        before,
        until: Instant::now() + TRIAL_FOR,
    });
    w.look = Look::of(&package.palette);
}

/// Keeps the theme on trial.
fn keep(w: &mut Window) {
    if let Some(trial) = w.areas.themes.trial.take() {
        w.look = trial.before;
        super::choose(w, &trial.id);
    }
}

/// Ends the trial: the theme from before shows again.
fn revert(w: &mut Window) {
    if let Some(trial) = w.areas.themes.trial.take() {
        w.look = trial.before;
    }
}

/// The theme on trial: its name, the seconds left, Revert and Keep.
fn trial_banner(w: &Window, trial: &Trial) -> El {
    let look = &w.look;
    let left = trial
        .until
        .saturating_duration_since(Instant::now())
        .as_secs();
    row()
        .key("settings/themes/trial")
        .w_full()
        .px(14.0)
        .py(8.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .fill(look.raised)
        .child(
            text(icebreak_text::i18n::fill(
                tr("Trying {} · back in {} s"),
                &[&trial.name, &left],
            ))
            .font(type_::NAME)
            .color(look.text)
            .grow(1.0)
            .truncate(),
        )
        .child(small_button(
            look,
            "settings/themes/trial/revert",
            tr("Revert"),
            Kind::Plain,
            revert,
        ))
        .child(small_button(
            look,
            "settings/themes/trial/keep",
            tr("Keep"),
            Kind::Primary,
            keep,
        ))
}

/// Counts the trial down a second at a time, and ends it when it's up.
/// True when the view changed.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let Some(trial) = &w.areas.themes.trial else {
        return false;
    };
    let now = Instant::now();
    if now >= trial.until {
        revert(w);
        return true;
    }
    let left = trial.until - now;
    tx.wake_after_key(TRIAL, left.min(Duration::from_secs(1)));
    let shown = left.as_secs();
    let changed = w.areas.themes.trial_shown != Some(shown);
    w.areas.themes.trial_shown = Some(shown);
    changed
}
