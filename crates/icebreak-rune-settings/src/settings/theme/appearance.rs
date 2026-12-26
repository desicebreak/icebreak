//! Appearance: the theme (each built-in one by family, the person's own,
//! Browse themes, Import and New theme), the font, text, menus, the
//! sidebar and people's profiles.

use crate::settings::WindowSettings2;
use icebreak_rune_kit::icons;
use std::path::PathBuf;

use icebreak_text::i18n::{fill, tr};
use icebreak_themes::theme::{self as palette, BUILT_IN};
use rune::{El, col, el, row, text};

use super::super::{
    Section,
    catalog::{Card, Key, Tab},
    desktop::flag_switch,
    form,
    picking::{self, Purpose},
};
use icebreak_rune_kit::{
    look::{Look, type_},
    widgets::{Kind, small_button},
    window::Window,
};

/// A theme tile's width and its small window's height.
const TILE: f32 = 132.0;
const SAMPLE: f32 = 64.0;
/// The buttons beside the Theme card's title.
const HEAD_BUTTON: f32 = 38.0;

/// How the last import, export or copy went, in the danger's ink if it
/// failed.
pub(super) fn note(w: &Window) -> Option<El> {
    let (note, wrong) = w.areas.themes.note.as_ref()?;
    Some(
        text(note.as_str())
            .key("settings/theme-note")
            .font(type_::SMALL)
            .color(if *wrong { w.look.danger } else { w.look.muted })
            .w_full()
            .wrap(),
    )
}

pub(in crate::settings) fn page(w: &Window) -> El {
    let mut page = col().w_full().gap(32.0);
    if let Some(note) = note(w) {
        page = page.child(note);
    }
    page = page.child(theme_card(w));
    let options = super::package_options::rows(w);
    if !options.is_empty() {
        page = page.child(form::titled(w, tr("Theme options"), options));
    }
    page.child(form::card(w, Card::Font, font_rows(w)))
        .child(form::card(
            w,
            Card::Text,
            vec![
                flag_switch(w, "settings/readable-text", Key::ReadableText),
                flag_switch(w, "settings/text-glow", Key::TextGlow),
            ],
        ))
        .child(menus(w))
        .child(form::card(
            w,
            Card::Sidebar,
            vec![
                flag_switch(w, "settings/dock-people", Key::DockPeople),
                flag_switch(w, "settings/boost-goal", Key::BoostGoal),
                flag_switch(w, "settings/plain-folder-icons", Key::PlainFolderIcons),
                activity_cards(w),
            ],
        ))
        .child(form::card(
            w,
            Card::People,
            [
                ("settings/profile-effects", Key::ProfileEffects),
                ("settings/decorations", Key::Decorations),
                ("settings/nameplates", Key::Nameplates),
                ("settings/moving-cosmetics", Key::MovingCosmetics),
                ("settings/name-styles", Key::NameStyles),
                ("settings/name-colours", Key::NameColours),
                ("settings/server-tags", Key::ServerTags),
                ("settings/profile-frames", Key::ProfileFrames),
                ("settings/badges", Key::Badges),
                ("settings/profile-backgrounds", Key::ProfileBackgrounds),
                ("settings/card-connections", Key::CardConnections),
            ]
            .into_iter()
            .map(|(id, key)| flag_switch(w, id, key))
            .collect(),
        ))
}

/// The member list's activity cards, which the core keeps (the panel's
/// eye writes it too).
fn activity_cards(w: &Window) -> El {
    let shown = !w.client.state().activity_cards_hidden;
    form::switch(
        w,
        "settings/activity-cards",
        Key::ActivityCards,
        shown,
        |w| {
            let hidden = !w.client.state().activity_cards_hidden;
            w.prefs.put("activity_cards_hidden", &hidden);
            w.dispatch(icebreak_app_state::Action::ActivityCardsHidden(hidden));
        },
    )
}

/// Submenus: beside the menu (the default) or folded down inside it, and
/// whether folding slides.
fn menus(w: &Window) -> El {
    let folds = !w.prefs.flag("submenus_beside", true);
    let mut rows = vec![form::setting(
        w,
        "settings/submenus",
        Key::Submenus,
        Some(form::choice(
            w,
            "settings/submenus",
            &[tr("Open beside"), tr("Fold down")],
            Some(usize::from(folds)),
            |w, at| w.prefs.put("submenus_beside", &(at == 0)),
        )),
    )];
    if folds {
        rows.push(flag_switch(
            w,
            "settings/submenus-slide",
            Key::SubmenusSlide,
        ));
    }
    form::card(w, Card::Menus, rows)
}

/// The theme card: its actions, the filter and the theme shown, each
/// built-in theme by family, the person's own, and a note while an
/// installed package shows.
fn theme_card(w: &Window) -> El {
    let look = &w.look;
    let ui = &w.areas.themes;
    let mut actions = row()
        .gap(8.0)
        .child(
            small_button(
                look,
                "settings/theme/browse",
                tr("Browse themes"),
                Kind::Plain,
                |w| {
                    w.areas.themes.tab = Tab::Installed;
                    w.show_section(Section::Themes);
                },
            )
            .h(HEAD_BUTTON),
        )
        .child(
            small_button(
                look,
                "settings/theme/import",
                tr("Import"),
                Kind::Plain,
                |w| w.areas.themes.import_open = !w.areas.themes.import_open,
            )
            .h(HEAD_BUTTON),
        );
    actions = actions.child(
        small_button(
            look,
            "settings/theme/new",
            tr("New theme"),
            Kind::Plain,
            super::editor::new_theme,
        )
        .h(HEAD_BUTTON),
    );
    let mut rows = Vec::new();
    if ui.import_open {
        rows.push(
            row()
                .key("settings/theme/import-menu")
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(6.0)
                .child(small_button(
                    look,
                    "settings/theme/import/file",
                    tr("From file"),
                    Kind::Plain,
                    |w| {
                        w.areas.themes.import_open = false;
                        picking::pick(
                            w,
                            Purpose::ThemeImport,
                            tr("Import theme"),
                            vec![(tr("Icebreak theme"), &["toml"])],
                            false,
                        );
                    },
                ))
                .child(
                    small_button(
                        look,
                        "settings/theme/import/clipboard",
                        tr("From clipboard"),
                        Kind::Plain,
                        |_| {},
                    )
                    .on_press(|w: &mut Window, tx: &mut rune::Tx| {
                        w.areas.themes.import_open = false;
                        super::paste(tx);
                    }),
                ),
        );
    }
    let filter = ui.filter;
    let current = ui.shelf.name(super::chosen_id(w));
    rows.push(
        row()
            .w_full()
            .px(12.0)
            .py(8.0)
            .gap(10.0)
            .items_center()
            .child(form::choice(
                w,
                "settings/theme/filter",
                &[tr("All"), tr("Dark"), tr("Light")],
                Some(filter),
                |w, at| w.areas.themes.filter = at,
            ))
            .child(el().grow(1.0))
            .children(current.map(|current| {
                text(fill(tr("Current: {}"), &[&current]))
                    .font(type_::SMALL)
                    .color(look.muted)
                    .truncate()
            })),
    );
    let includes = |theme: &palette::Theme| match filter {
        1 => theme.dark,
        2 => !theme.dark,
        _ => true,
    };
    for family in BUILT_IN.chunk_by(|a, b| a.family == b.family) {
        let heading = family[0].family;
        let tiles: Vec<El> = family
            .iter()
            .filter(|built_in| includes(&built_in.theme))
            .map(|built_in| {
                let label = built_in
                    .name
                    .strip_prefix(heading)
                    .and_then(|suffix| suffix.strip_prefix(' '))
                    .unwrap_or(built_in.name);
                swatch(w, built_in.id, label, &built_in.theme)
            })
            .collect();
        rows.extend(group(w, heading, tiles));
    }
    let mut custom: Vec<_> = ui
        .shelf
        .custom
        .iter()
        .filter(|custom| includes(&custom.theme))
        .collect();
    custom.sort_by(|a, b| super::super::catalog::cmp_ignore_case(&a.name, &b.name));
    let tiles: Vec<El> = custom
        .into_iter()
        .map(|custom| tile(w, &custom.id, &custom.name, &custom.theme, true))
        .collect();
    rows.extend(group(w, tr("Custom themes"), tiles));
    if let Some(package) = ui
        .shelf
        .installed
        .iter()
        .find(|package| w.prefs.theme.as_deref() == Some(package.id.as_str()))
    {
        rows.push(form::note(
            w,
            fill(
                tr("Showing {}, an installed theme. Choose one above, or manage it in Themes."),
                &[&package.name],
            ),
        ));
    }
    form::card_with(w, Card::Theme, Some(actions), rows)
}

/// The square previews the chat and sidebar colours. Custom themes keep
/// their larger, labelled tile with an edit button.
fn swatch(w: &Window, id: &str, name: &str, colours: &palette::Theme) -> El {
    let look = &w.look;
    let sample = Look::of(colours);
    let current = super::chosen_id(w) == id;
    let chosen = id.to_owned();
    let mut tile = row()
        .key(format!("settings/theme/{id}"))
        .role("button")
        .label(name)
        .help(name)
        .focusable(true)
        .size(48., 48.)
        .radius(8.)
        .gradient(sample.sidebar, sample.chat)
        .border(
            if current { 2. } else { 1. },
            if current { look.accent } else { look.line },
        )
        .on_press(move |w: &mut Window| {
            w.areas.themes.note = None;
            super::choose(w, &chosen);
        });
    if current {
        tile = tile.child(
            row()
                .size(18., 18.)
                .radius(9.)
                .absolute(36., -8.)
                .center()
                .fill(look.accent)
                .child(icons::draw(&icons::CHECK, 12., look.on_accent)),
        );
    }
    tile
}

/// A family's tiles under its name; nothing while the filter leaves none.
fn group(w: &Window, heading: &str, tiles: Vec<El>) -> Option<El> {
    if tiles.is_empty() {
        return None;
    }
    let mut grid = row().w_full().gap(8.0).flex_wrap();
    for tile in tiles {
        grid = grid.child(tile);
    }
    Some(
        col()
            .w_full()
            .px(12.0)
            .py(6.0)
            .gap(10.0)
            .child(
                text(heading.to_owned())
                    .font(type_::MENU)
                    .color(w.look.text),
            )
            .child(grid),
    )
}

/// A theme to choose: a small window in its colours and its name, ringed
/// in the accent while it shows, with Edit on the person's own.
pub(super) fn tile(w: &Window, id: &str, name: &str, colours: &palette::Theme, own: bool) -> El {
    let look = &w.look;
    let current = super::chosen_id(w) == id;
    let sample = Look::of(colours);
    let chosen = id.to_owned();
    let window = row()
        .w_full()
        .h(SAMPLE)
        .radius(6.0)
        .fill(sample.chat)
        .child(el().w(12.0).h_full().fill(sample.rail))
        .child(el().w(30.0).h_full().fill(sample.sidebar))
        .child(
            col()
                .grow(1.0)
                .padding(8.0)
                .gap(6.0)
                .child(el().size(28.0, 4.0).radius(2.0).fill(sample.text))
                .child(el().size(44.0, 3.0).radius(1.5).fill(sample.muted))
                .child(el().size(10.0, 10.0).radius(5.0).fill(sample.accent)),
        );
    let mut label = row().w_full().gap(4.0).items_center().child(
        text(name.to_owned())
            .font(if current { type_::NAME } else { type_::ROW })
            .color(if current { look.text } else { look.secondary })
            .grow(1.0)
            .truncate(),
    );
    if own {
        let edited = id.to_owned();
        label = label.child(
            icons::icon_button(
                look,
                format!("settings/theme/{id}/edit"),
                &icons::PENCIL,
                tr("Edit"),
                Kind::Plain,
                move |w| {
                    super::editor::edit(w, &edited);
                },
            )
            .label(tr("Edit")),
        );
    }
    col()
        .key(format!("settings/theme/{id}"))
        .role("button")
        .label(name.to_owned())
        .focusable(true)
        .w(TILE)
        .padding(6.0)
        .gap(4.0)
        .radius(10.0)
        .border(
            if current { 2.0 } else { 1.0 },
            if current { look.accent } else { look.line },
        )
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.areas.themes.note = None;
            super::choose(w, &chosen);
        })
        .child(window)
        .child(label)
}

/// The font files the window draws in, as `layout.toml` keeps them.
fn font_files(w: &Window) -> Vec<String> {
    w.prefs.get("ui_font_files").unwrap_or_default()
}

/// Adds the files chosen to those kept.
pub(super) fn add_fonts(w: &mut Window, chosen: &[PathBuf]) {
    let mut files = font_files(w);
    for path in chosen {
        let path = path.to_string_lossy().into_owned();
        if !files.contains(&path) {
            files.push(path);
        }
    }
    w.prefs.put("ui_font_files", &files);
}

/// Your own font: its files with Remove, Choose font files and Reset to
/// default; and font smoothing.
fn font_rows(w: &Window) -> Vec<El> {
    let look = &w.look;
    let files = font_files(w);
    let mut below = col().w_full().gap(6.0);
    for (index, file) in files.iter().enumerate() {
        let name = std::path::Path::new(file)
            .file_name()
            .map_or_else(|| file.clone(), |name| name.to_string_lossy().into_owned());
        below = below.child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    text(name)
                        .font(type_::ROW)
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(small_button(
                    look,
                    format!("settings/font/{index}/remove"),
                    tr("Remove"),
                    Kind::Plain,
                    move |w| {
                        let mut files = font_files(w);
                        if index < files.len() {
                            files.remove(index);
                            w.prefs.put("ui_font_files", &files);
                        }
                    },
                )),
        );
    }
    if !files.is_empty() {
        below = below.child(small_button(
            look,
            "settings/font/reset",
            tr("Reset to default"),
            Kind::Plain,
            |w| w.prefs.put("ui_font_files", &Vec::<String>::new()),
        ));
    }
    let choose = small_button(
        look,
        "settings/font/choose",
        tr("Choose font files"),
        Kind::Plain,
        |w| {
            picking::pick(
                w,
                Purpose::Fonts,
                tr("Choose font files"),
                vec![(tr("Fonts"), &["ttf", "otf", "ttc", "woff"])],
                true,
            );
        },
    );
    let font = form::setting_with(
        w,
        "settings/font",
        Key::Font,
        form::Words {
            hint: Some(tr(
                "Draw all of Icebreak in your own font. Code and emoji keep their fonts.",
            )),
            more: Some(tr(
                "Choose its TTF, OTF, TTC or WOFF files, every weight and italic you have. WOFF2 isn't supported.",
            )),
        },
        Some(choose),
        (!files.is_empty()).then_some(below),
    );
    let smoothing = match w.prefs.get::<String>("font_smoothing").as_deref() {
        Some("none") => 0,
        Some("subpixel") => 2,
        _ => 1,
    };
    let smooth = form::setting(
        w,
        "settings/font-smoothing",
        Key::FontSmoothing,
        Some(form::choice(
            w,
            "settings/font-smoothing",
            &[tr("None"), tr("Grayscale"), tr("Subpixel")],
            Some(smoothing),
            |w, at| {
                w.prefs
                    .put("font_smoothing", &["none", "grayscale", "subpixel"][at]);
            },
        )),
    );
    vec![font, smooth]
}
