//! The review of a plugin found by its address, over Settings → Plugins: what
//! it is, what it could do and where it comes from, before anything is
//! written.

use icebreak_plugins_ui::page::{
    self, DEFAULT_PAGES, Find, HOLDS_MESSAGES, Request, Review, Tone, permission_lines,
    short_commit,
};
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, row, text};

use icebreak_rune_kit::{
    icons,
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

use crate::{WindowPlugins, safe_mode::dialog_frame};

/// The review waiting for an answer, while Settings shows the page it's from.
fn waiting(w: &Window) -> Option<&Review> {
    let page = w.plugins_ui.page.as_ref().filter(|_| w.settings.open)?;
    match &page.find {
        Find::Review(review) => Some(review),
        _ => None,
    }
}

pub(crate) fn dialog(w: &Window) -> Option<El> {
    waiting(w).map(|review| dialog_frame(w, "plugin-review", body(w, review)))
}

/// Answers no to the review that is open; whether one was.
pub(crate) fn dismiss(w: &mut Window) -> bool {
    let open = waiting(w).is_some();
    if open {
        answer(w, false);
    }
    open
}

fn answer(w: &mut Window, install: bool) {
    w.plugins_ui.review_understood = false;
    if install {
        w.plugins_ui.address.clear();
        w.plugin_request(Request::Confirm);
        w.plugin_request(Request::Write);
    } else {
        w.plugin_request(Request::Cancel);
    }
}

fn body(w: &Window, review: &Review) -> El {
    let look = &w.look;
    let line = |words: &str, color| text(words).font(type_::ROW).color(color).w_full().wrap();
    let small = |words: String| text(words).font(type_::SMALL).color(look.muted);

    let mut body = col()
        .w_full()
        .gap(12.0)
        .child(
            text(fill(tr("Install {}?"), &[&review.name]))
                .font(type_::TITLE)
                .color(look.text)
                .w_full()
                .wrap(),
        )
        .child(
            small(match review.authors.is_empty() {
                true => format!("v{}", review.version),
                false => format!("v{} · {}", review.version, review.authors.join(", ")),
            })
            .w_full()
            .wrap(),
        );
    if !review.description.is_empty() {
        body = body.child(line(&review.description, look.secondary));
    }

    let mut can = col().w_full().gap(4.0);
    let lines = permission_lines(&review.capabilities, &review.network);
    if lines.is_empty() && !review.blocks {
        can = can.child(line(tr("Asks for no permissions."), look.text));
    }
    for permission in &lines {
        let color = match permission.tone {
            Tone::Warning | Tone::Danger => look.danger,
            _ => look.text,
        };
        can = can.child(line(&permission.text, color));
    }
    if review.blocks {
        can = can.child(line(HOLDS_MESSAGES, look.danger));
    }
    if review.memory_pages > DEFAULT_PAGES {
        can = can.child(line(&page::memory(review.memory_pages).0, look.danger));
    }
    for needed in &review.dependencies {
        can = can.child(line(
            &fill(tr("Needs {} {}"), &[&needed.name, &needed.version]),
            look.text,
        ));
    }
    if let Some(assets) = &review.assets {
        can = can.child(line(assets, look.secondary));
    }
    body = body.child(can);

    let mut from = review.source.clone();
    if !review.path.is_empty() {
        from = format!("{from} · {}", review.path);
    }
    if !review.commit.is_empty() {
        from = format!("{from} · {}", short_commit(&review.commit));
    }
    let mut from = small(from).w_full().wrap();
    // An address has few places to break, and a phone's card is narrow.
    if w.compact() {
        from = from.wrap_anywhere();
    }
    body = body.child(
        col().w_full().gap(2.0).child(from).child(
            small(tr("Nobody at Icebreak has reviewed this plugin.").to_owned())
                .color(look.danger)
                .w_full()
                .wrap(),
        ),
    );

    let understood = review.powerful.is_empty() || w.plugins_ui.review_understood;
    if !review.powerful.is_empty() {
        body = body.child(powerful(w, review));
    }
    let mut install = small_button(
        look,
        "plugin-review/install",
        tr("Install"),
        Kind::Primary,
        move |w| {
            if understood {
                answer(w, true);
            }
        },
    );
    if !understood {
        install = install.opacity(0.5).disabled(true);
    }
    body.child(
        row()
            .w_full()
            .gap(8.0)
            .justify_end()
            .child(small_button(
                look,
                "plugin-review/cancel",
                tr("Cancel"),
                Kind::Plain,
                |w| answer(w, false),
            ))
            .child(install),
    )
}

/// The powerful permissions, in the danger tone, with a box to tick that they
/// are understood.
fn powerful(w: &Window, review: &Review) -> El {
    let look = &w.look;
    let mut boxed = col()
        .w_full()
        .padding(10.0)
        .gap(8.0)
        .radius(8.0)
        .border(1.0, look.danger);
    for sentence in &review.powerful {
        boxed = boxed.child(
            text(sentence)
                .font(type_::ROW)
                .color(look.danger)
                .w_full()
                .wrap(),
        );
    }
    let ticked = w.plugins_ui.review_understood;
    boxed.child(
        row()
            .key("plugin-review/understood")
            .role("checkbox")
            .label(tr("I understand what it could do"))
            .focusable(true)
            .w_full()
            .py(4.0)
            .gap(8.0)
            .items_center()
            .child(icons::checkbox(look, ticked))
            .child(
                text(tr("I understand what it could do"))
                    .font(type_::ROW)
                    .color(look.text)
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
            )
            .on_press(|w: &mut Window| {
                w.plugins_ui.review_understood = !w.plugins_ui.review_understood;
            }),
    )
}
