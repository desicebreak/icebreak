//! Window's cards that change how the window looks on the desktop: the
//! app's and the tray's icons, the title bar, and how see-through the
//! window is. They keep their choices in `layout.toml`; the
//! icons show from the next start, and Rune keeps its window solid.

use icebreak_protocol::desktop::{IconChoice, IconTarget};
use icebreak_text::i18n::{fill, tr, tr_ctx};
use icebreak_themes::{theme::BUILT_IN, themes::window::Look};
use rune::{El, col, row, text};
use serde::{Deserialize, Serialize};

use super::super::{
    catalog::{Card, Key},
    dropdown, form,
    picking::{self, Purpose},
};
use icebreak_rune_calls::call::slider::Slider;
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

/// Windows' material behind a blurred window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Backdrop {
    #[default]
    Acrylic,
    Mica,
    MicaAlt,
}

impl Backdrop {
    const ALL: [Self; 3] = [Self::Acrylic, Self::Mica, Self::MicaAlt];
}

/// How see-through the window is, as `layout.toml` keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct See {
    follow_theme: bool,
    amount: u8,
    look: Look,
    tint: u8,
    edges: bool,
    grain: bool,
    each_pane: bool,
    backdrop: Backdrop,
}

impl Default for See {
    fn default() -> Self {
        Self {
            follow_theme: true,
            amount: 0,
            look: Look::Clear,
            tint: 40,
            edges: true,
            grain: true,
            each_pane: true,
            backdrop: Backdrop::Acrylic,
        }
    }
}

fn see(w: &Window) -> See {
    w.prefs.get("see_through").unwrap_or_default()
}

fn change(w: &mut Window, change: impl FnOnce(&mut See)) {
    let mut see = see(w);
    change(&mut see);
    w.prefs.put("see_through", &see);
}

pub(in crate::settings) fn cards(w: &Window) -> El {
    let mut out = col().w_full().gap(14.0);
    if w.around.desktop().supports_desktop_icons() {
        out = out.child(icons_card(w));
    }
    out.child(title_bar_card(w)).child(see_through_card(w))
}

/// The application's icon, whether the tray shows it too, and the tray's
/// own while it doesn't.
fn icons_card(w: &Window) -> El {
    let prefs = &w.prefs;
    let follows = prefs.tray_uses_application_icon.unwrap_or(true);
    let mut rows = vec![
        form::setting_below(
            w,
            "settings/app-icon",
            Key::AppIcon,
            None,
            Some(icon_grid(
                w,
                IconTarget::Application,
                &prefs.application_icon,
            )),
        ),
        form::switch(
            w,
            "settings/tray-follows",
            Key::TrayIcon,
            follows,
            move |w| {
                w.prefs.tray_uses_application_icon = Some(!follows);
                w.prefs.put("tray_uses_application_icon", &!follows);
            },
        ),
    ];
    if !follows {
        let tray = prefs.tray_icon.clone().unwrap_or_default();
        rows.push(form::line_row(
            w,
            "settings/tray-icon",
            tr("Tray icon"),
            "",
            None,
        ));
        rows.push(icon_grid(w, IconTarget::Tray, &tray).px(12.0));
    }
    if let Some(error) = &w.areas.themes.icon_error {
        rows.push(form::warning(w, error.as_str()));
    }
    form::card(w, Card::AppIcon, rows)
}

fn target_key(target: IconTarget) -> &'static str {
    match target {
        IconTarget::Application => "app",
        IconTarget::Tray => "tray",
    }
}

/// Each built-in theme's icon, then the person's own picture.
fn icon_grid(w: &Window, target: IconTarget, chosen: &IconChoice) -> El {
    let prefix = format!("settings/{}-icon", target_key(target));
    let custom = *chosen == IconChoice::Custom;
    let own = if custom {
        tr("Custom image")
    } else {
        tr("Upload image…")
    };
    let (list, id) = match target {
        IconTarget::Application => ("app-icon", "settings/app-icon/choice"),
        IconTarget::Tray => ("tray-icon", "settings/tray-icon/choice"),
    };
    let current = if custom {
        Some(BUILT_IN.len())
    } else {
        BUILT_IN
            .iter()
            .position(|preset| *chosen == icon_of(preset.id))
    };
    let items = BUILT_IN
        .iter()
        .map(|preset| dropdown::Item {
            key: format!("{prefix}/{}", preset.id),
            name: preset.name,
        })
        .chain([dropdown::Item {
            key: format!("{prefix}/custom"),
            name: own,
        }]);
    let grid = dropdown::view(
        w,
        id,
        list,
        items,
        current,
        "",
        move |w, at, _| match BUILT_IN.get(at) {
            Some(preset) => choose_icon(w, target, icon_of(preset.id)),
            None => pick_icon(w, target),
        },
    );
    let mut out = col().w_full().gap(8.0).child(grid);
    if custom {
        out = out.child(row().child(small_button(
            &w.look,
            format!("{prefix}/replace"),
            tr("Replace"),
            Kind::Plain,
            move |w| pick_icon(w, target),
        )));
    }
    out
}

fn icon_of(preset: &str) -> IconChoice {
    if preset == "yap" {
        IconChoice::Default
    } else {
        IconChoice::Theme(preset.into())
    }
}

fn pick_icon(w: &mut Window, target: IconTarget) {
    picking::pick(
        w,
        Purpose::Icon(target == IconTarget::Application),
        tr("Choose an icon"),
        vec![(tr("Images"), &["png", "ico", "jpg", "jpeg", "webp"])],
        false,
    );
}

fn choose_icon(w: &mut Window, target: IconTarget, choice: IconChoice) {
    w.areas.themes.icon_error = None;
    if w.prefs.tray_uses_application_icon.is_none() {
        let follows = w.prefs.tray_icon.is_none();
        w.prefs.tray_uses_application_icon = Some(follows);
        w.prefs.put("tray_uses_application_icon", &follows);
    }
    match target {
        IconTarget::Application => {
            w.prefs.put("application_icon", &choice);
            w.prefs.application_icon = choice;
        }
        IconTarget::Tray => {
            w.prefs.put("tray_icon", &choice);
            w.prefs.tray_icon = Some(choice);
        }
    }
}

/// The picture chosen for an icon: made an icon and saved, then chosen.
pub(in crate::settings) fn picked_icon(w: &mut Window, application: bool, path: &std::path::Path) {
    let target = if application {
        IconTarget::Application
    } else {
        IconTarget::Tray
    };
    let desktop = w.around.desktop();
    let saved = desktop
        .prepare_icon(path)
        .and_then(|png| desktop.save_icon(w.client.root(), target, &png));
    match saved {
        Ok(()) => choose_icon(w, target, IconChoice::Custom),
        Err(error) => w.areas.themes.icon_error = Some(error),
    }
}

/// "Use the system title bar", and Discord's bar under it or in
/// Icebreak's own.
fn title_bar_card(w: &Window) -> El {
    let system = icebreak_rune_kit::titlebar::system(&w.prefs);
    let (label, off) = if system {
        (
            tr("Show Discord's bar under it"),
            tr("Off, the desktop's title bar alone, and the Inbox in the channel's header."),
        )
    } else {
        (
            tr("Show Discord's bar in it"),
            tr(
                "Off, a slim bar keeps only the window's buttons, and the Inbox goes to the channel's header.",
            ),
        )
    };
    let bar = w.prefs.flag("discord_bar", true);
    let rows = vec![
        form::switch(
            w,
            "settings/system-title-bar",
            Key::SystemTitleBar,
            system,
            move |w| {
                w.prefs.put("system_title_bar", &!system);
            },
        ),
        form::line_row(
            w,
            "settings/discord-bar",
            label,
            off,
            Some(
                form::pill(w, bar)
                    .key("settings/discord-bar/switch")
                    .role("button")
                    .label(label)
                    .focusable(true)
                    .on_press(move |w: &mut Window| w.prefs.put("discord_bar", &!bar)),
            ),
        ),
    ];
    form::card(w, Card::TitleBar, rows)
}

/// How much of the desktop shows through, and whether it's blurred or
/// frosted.
fn see_through_card(w: &Window) -> El {
    let see = see(w);
    let rests = if cfg!(windows) {
        Some(tr("The window can't be see-through on Windows yet."))
    } else if w.prefs.software_rendering {
        Some(tr(
            "The window can be see-through only while the GPU draws it. Turn on GPU rendering in Advanced.",
        ))
    } else {
        None
    };
    if let Some(rests) = rests {
        let row = form::setting_with(
            w,
            "settings/see-through",
            Key::SeeThrough,
            form::Words {
                hint: Some(rests),
                more: None,
            },
            None,
            None,
        );
        return form::card(w, Card::SeeThrough, vec![row]);
    }
    let mut below = col().w_full().gap(8.0).child(form::choice_wide(
        w,
        "settings/see-through/follow",
        &[tr("Follow the theme"), tr("My own")],
        Some(usize::from(!see.follow_theme)),
        |w, at| change(w, |see| see.follow_theme = at == 0),
    ));
    let themed = w
        .areas
        .themes
        .shelf
        .installed
        .iter()
        .find(|package| w.prefs.theme.as_deref() == Some(package.id.as_str()))
        .and_then(|package| package.window)
        .filter(|_| see.follow_theme);
    if let Some(window) = themed {
        let look = match window.look {
            Look::Clear => tr("clear"),
            Look::Blurred => tr("blurred"),
            Look::Frosted => tr("frosted glass"),
        };
        below = below.child(form::note_flush(
            w,
            if window.amount == 0 {
                tr("This theme keeps the window solid. Choose My own to set your own.").to_owned()
            } else {
                fill(
                    tr("This theme makes the window {0}% see-through, {1}. Choose My own to set your own."),
                    &[&window.amount, &look],
                )
            },
        ));
        return see_through_rows(w, below);
    }
    if see.follow_theme {
        below = below.child(form::note_flush(
            w,
            tr("This theme doesn't set a window look, so yours shows."),
        ));
    }
    below = below
        .child(percent(
            w,
            "settings/see-through/amount",
            tr("See-through"),
            see.amount,
            |see, at| {
                see.amount = at;
            },
        ))
        .child(form::note_flush(
            w,
            tr("Text, menus and popouts stay solid. 0% is the solid window."),
        ));
    if see.amount == 0 {
        return see_through_rows(w, below);
    }
    let at = Look::ALL.iter().position(|look| *look == see.look);
    below = below.child(form::choice_wide(
        w,
        "settings/see-through/look",
        &[
            tr_ctx("window look", "Clear"),
            tr("Blurred"),
            tr("Frosted glass"),
        ],
        at,
        |w, at| change(w, |see| see.look = Look::ALL[at]),
    ));
    if see.look.blurs() {
        below = below.child(form::note_flush(
            w,
            if w.around.blur_supported() {
                tr("Your system blurs what's behind the window, as strongly as it blurs its own.")
            } else {
                tr("Your system doesn't support blur behind windows, so this is tint only.")
            },
        ));
    }
    if cfg!(windows) && see.look.blurs() {
        let at = Backdrop::ALL
            .iter()
            .position(|backdrop| *backdrop == see.backdrop);
        below = below.child(form::choice_wide(
            w,
            "settings/see-through/backdrop",
            &[tr("Acrylic (strong)"), tr("Mica (light)"), tr("Mica Alt")],
            at,
            |w, at| change(w, |see| see.backdrop = Backdrop::ALL[at]),
        ));
    }
    if see.look == Look::Frosted {
        below = below
            .child(percent(w, "settings/see-through/frost", tr("Frost"), see.tint, |see, at| {
                see.tint = at;
            }))
            .child(form::note_flush(w, tr("The frost's light wash over the blur.")))
            .child(glass_switch(
                w,
                "edges",
                tr("Glass edges"),
                tr("A light line along the top and left, and a soft shadow inside the edges, as themes' glass has."),
                see.edges,
                |see| see.edges = !see.edges,
            ))
            .child(glass_switch(
                w,
                "grain",
                tr("Grain"),
                tr("Fine noise in the frost, as on frosted glass."),
                see.grain,
                |see| see.grain = !see.grain,
            ))
            .child(glass_switch(
                w,
                "each-pane",
                tr("Frost each pane"),
                tr("The server list and channels, and the conversation, are each their own sheet of glass. Off, the whole window is one."),
                see.each_pane,
                |see| see.each_pane = !see.each_pane,
            ));
    }
    see_through_rows(w, below)
}

fn see_through_rows(w: &Window, below: El) -> El {
    let row = form::setting_below(
        w,
        "settings/see-through",
        Key::SeeThrough,
        None,
        Some(below),
    );
    form::card(w, Card::SeeThrough, vec![row])
}

/// A percentage on a slider, named `label`.
fn percent(w: &Window, id: &str, label: &str, now: u8, set: fn(&mut See, u8)) -> El {
    row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(text(label).font(type_::ROW).color(w.look.text).grow(1.0))
        .child(
            Slider {
                key: format!("{id}/slider"),
                label: label.into(),
                value: u32::from(now),
                end: 100,
                shown: format!("{now}%"),
            }
            .line(w, move |w, value, _| {
                change(w, |see| set(see, value.min(100) as u8));
            }),
        )
}

fn glass_switch(w: &Window, id: &str, label: &str, hint: &str, on: bool, flip: fn(&mut See)) -> El {
    form::line_row(
        w,
        &format!("settings/see-through/{id}"),
        label,
        hint,
        Some(
            form::pill(w, on)
                .key(format!("settings/see-through/{id}/switch"))
                .role("button")
                .label(label)
                .focusable(true)
                .on_press(move |w: &mut Window| change(w, flip)),
        ),
    )
}
