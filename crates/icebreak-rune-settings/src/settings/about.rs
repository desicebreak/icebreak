//! About: the build, its updates and Icebreak's links; and the notice under
//! Settings' sections while a newer release is out. What the updates show
//! is the desktop's (`crate::updates`), asked as About draws, which reads
//! no files.

use crate::updates::WindowUpdates;
use icebreak_protocol::desktop::{UpdateStatus, UpdatesShown};
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, Tx, col, el, row, text};

use super::{Section, form};
use icebreak_rune_kit::{
    look::{Look, type_},
    widgets::{Kind, presence_color, small_button},
    window::Window,
};

/// About's links.
const WEBSITE: &str = "https://desu.re";
const GITHUB: &str = "https://github.com/desicebreak/icebreak";
const SPONSOR: &str = "https://github.com/sponsors/blockgameentity";

/// The tallest the release's notes stand before they scroll.
const NOTES_MOST: f32 = 220.0;

/// Under Settings' sections while a newer release is out: a click goes to
/// About.
pub(super) fn update_notice(w: &Window) -> Option<El> {
    let shown = w.updates_shown()?;
    if shown.status != UpdateStatus::Available {
        return None;
    }
    let look = &w.look;
    let label = i18n::fill(tr("Update available · {}"), &[&shown.latest]);
    Some(
        row()
            .key("settings/update-notice")
            .role("button")
            .label(label.as_str())
            .focusable(true)
            .w_full()
            .px(12.0)
            .py(6.0)
            .radius(4.0)
            .fill(look.accent.alpha(0.14))
            .hover(look.accent.alpha(0.22))
            .on_press(|w: &mut Window| w.settings.section = Section::About)
            .child(
                text(label)
                    .font(type_::NAME)
                    .color(look.accent)
                    .wrap()
                    .grow(1.0),
            ),
    )
}

pub(super) fn about_page(w: &Window) -> El {
    let look = &w.look;
    let build = &w.updates.build;
    let tint = match build.tone {
        0 => presence_color(look, icebreak_model::chat::Presence::Online),
        1 => look.accent,
        _ => look.danger,
    };
    let mut channel = row().child(text(tr(build.channel)).font(type_::NAME).color(tint));
    if !build.details.is_empty() {
        channel = channel.child(
            text(format!(" · {}", build.details))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    let copied = w.updates.copied_until.is_some();
    let copy = row()
        .key("settings/copy-version")
        .role("button")
        .label(tr("Copy version"))
        .description(tr("Click to copy"))
        .focusable(true)
        .h(30.0)
        .px(10.0)
        .center()
        .radius(6.0)
        .fill(look.chat)
        .hover(look.hover)
        .on_press(|w: &mut Window, tx: &mut Tx| w.copy_version(tx))
        .child(
            text(if copied {
                tr("Copied")
            } else {
                tr("Copy version")
            })
            .key("settings/copy-version/words")
            .font(type_::SMALL)
            .color(look.text),
        );
    let card = row()
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .fill(look.raised)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(
                    text(build.headline.as_str())
                        .font(type_::HERO)
                        .color(look.text),
                )
                .child(channel),
        )
        .child(copy);

    let mut page = col().w_full().gap(32.0).child(card);
    if let Some(shown) = w.updates_shown() {
        let found = col()
            .w_full()
            .px(12.0)
            .gap(12.0)
            .children(updates_part(w, &shown));
        let mut rows = vec![
            found,
            form::toggle_row(
                w,
                "settings/check-updates",
                tr("Check for updates"),
                tr("When Icebreak starts, and every six hours after."),
                w.prefs.check_for_updates,
                |w| {
                    let on = !w.prefs.check_for_updates;
                    w.set_check_for_updates(on);
                },
            ),
        ];
        if w.prefs.check_for_updates {
            rows.push(form::toggle_row(
                w,
                "settings/nightlies",
                tr("Include nightly builds"),
                tr("The newest changes, before they're in a release."),
                w.prefs.update_nightlies,
                |w| {
                    let on = !w.prefs.update_nightlies;
                    w.prefs.set_update_nightlies(on);
                },
            ));
        }
        if !shown.by_hand {
            rows.push(
                form::line_row(
                    w,
                    "settings/auto-update",
                    tr("Install updates automatically"),
                    tr("Not available yet."),
                    Some(form::pill(w, false)),
                )
                .opacity(0.5),
            );
        }
        page = page.child(form::titled(w, tr("Updates"), rows));
    }
    let link = |key: &str, label: &str, page: &'static str| {
        small_button(
            look,
            format!("settings/link/{key}"),
            label,
            Kind::Plain,
            move |w| {
                w.client.queue_open_url(page);
            },
        )
    };
    let links = row()
        .px(12.0)
        .gap(8.0)
        .flex_wrap()
        .child(link("website", tr("Website"), WEBSITE))
        .child(link("github", "GitHub", GITHUB))
        .child(link("sponsor", tr("Sponsor"), SPONSOR));
    let icons = form::note(
        w,
        tr(
            "Icons from Solar by 480 Design (CC BY 4.0), many of them adapted, and from Lucide (ISC).",
        ),
    );
    page.child(form::titled(w, tr("Links"), vec![links, icons]))
}

/// About's Updates: what the last look found, the update's progress, the
/// release's notes and its buttons.
fn updates_part(w: &Window, shown: &UpdatesShown) -> Vec<El> {
    let look = &w.look;
    let mut parts = Vec::new();
    let note = |words: String| {
        text(words)
            .font(type_::SMALL)
            .color(look.muted)
            .w_full()
            .wrap()
    };
    if !shown.manager.is_empty() {
        parts.push(note(i18n::fill(
            tr("You installed Icebreak with {}, so update it there."),
            &[&shown.manager],
        )));
    }
    let status = match shown.status {
        UpdateStatus::Checking => tr("Checking for updates…").to_owned(),
        UpdateStatus::Current => tr("You're up to date.").to_owned(),
        UpdateStatus::Available => i18n::fill(tr("Icebreak {} is available."), &[&shown.latest]),
        UpdateStatus::Skipped => i18n::fill(
            tr("You skipped {}. We'll tell you about the next one."),
            &[&shown.latest],
        ),
        UpdateStatus::Failed => i18n::fill(tr("Couldn't check for updates: {}"), &[&shown.error]),
        UpdateStatus::Source => {
            tr("You're running a build from source, so there's nothing to update.").to_owned()
        }
        UpdateStatus::Idle if w.prefs.check_for_updates => String::new(),
        UpdateStatus::Idle => tr("Update checks are turned off.").to_owned(),
    };
    if !status.is_empty() {
        let ink = match shown.status {
            UpdateStatus::Available => look.accent,
            UpdateStatus::Failed => look.danger,
            _ => look.muted,
        };
        parts.push(
            text(status)
                .key("settings/update-status")
                .font(type_::ROW)
                .color(ink)
                .w_full()
                .wrap(),
        );
    }
    if shown.installing {
        parts.push(progress(look, shown));
    } else {
        if !shown.install_error.is_empty() {
            parts.push(
                text(i18n::fill(
                    tr("Couldn't update: {}"),
                    &[&shown.install_error],
                ))
                .font(type_::ROW)
                .color(look.danger)
                .w_full()
                .wrap(),
            );
        }
        if shown.status == UpdateStatus::Available && !shown.install_note.is_empty() {
            parts.push(note(shown.install_note.clone()));
        }
    }
    let offered = matches!(
        shown.status,
        UpdateStatus::Available | UpdateStatus::Skipped
    );
    if offered && !shown.notes.is_empty() {
        parts.push(
            text(i18n::fill(tr("What's new in {}"), &[&shown.latest]))
                .font(type_::ROW)
                .color(look.text),
        );
        parts.push(
            col()
                .key("settings/update-notes")
                .w_full()
                .max_h(NOTES_MOST)
                .radius(8.0)
                .fill(look.sidebar)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    text(shown.notes.clone())
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .w_full()
                        .wrap()
                        .padding(12.0),
                ),
        );
    }
    if !shown.installing {
        parts.push(buttons(look, shown, offered));
    }
    parts
}

/// How far the update has come, and Cancel while it can stop.
fn progress(look: &Look, shown: &UpdatesShown) -> El {
    let fraction = shown.install_progress.clamp(0.0, 1.0);
    let mut install = col()
        .w_full()
        .gap(8.0)
        .child(
            text(shown.install_text.clone())
                .font(type_::ROW)
                .color(look.text),
        )
        .child(
            row()
                .w_full()
                .h(6.0)
                .radius(3.0)
                .fill(look.sidebar)
                .child(el().h_full().grow(fraction).radius(3.0).fill(look.accent))
                .child(el().h_full().grow(1.0 - fraction)),
        );
    if shown.can_cancel {
        install = install.child(small_button(
            look,
            "settings/update-cancel",
            tr("Cancel"),
            Kind::Plain,
            Window::cancel_update,
        ));
    }
    install
}

/// Update and restart, View release, Skip this version and Check now, as
/// what the look found allows.
fn buttons(look: &Look, shown: &UpdatesShown, offered: bool) -> El {
    let available = shown.status == UpdateStatus::Available;
    let mut buttons = row().gap(8.0).flex_wrap();
    if available && shown.can_install {
        buttons = buttons.child(small_button(
            look,
            "settings/update-install",
            tr("Update and restart"),
            Kind::Primary,
            Window::install_update,
        ));
    }
    if offered {
        let primary = available && !shown.can_install;
        buttons = buttons.child(small_button(
            look,
            "settings/update-view",
            tr("View release"),
            if primary { Kind::Primary } else { Kind::Plain },
            Window::view_update,
        ));
    }
    if available {
        buttons = buttons.child(small_button(
            look,
            "settings/update-skip",
            tr("Skip this version"),
            Kind::Plain,
            Window::skip_update,
        ));
    }
    if shown.status != UpdateStatus::Checking {
        buttons = buttons.child(small_button(
            look,
            "settings/update-check",
            tr("Check now"),
            Kind::Plain,
            |w: &mut Window| w.look_for_updates(false),
        ));
    }
    buttons
}
