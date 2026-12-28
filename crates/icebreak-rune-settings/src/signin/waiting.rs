//! What a sign-in shows while the network or the person's other device has
//! the next word: the code to scan, the captcha in the browser, and the
//! keyring that isn't there.

use icebreak_app_state::SettingsAction;
use icebreak_protocol::backend::{SignInFlow, SignInStep};
use icebreak_rune_kit::widgets::{Kind, button, button_with};
use icebreak_text::i18n::{self, tr};
use rune::El;

use super::*;

/// The code to scan, or word that it was scanned.
pub(super) fn code(w: &Window, flow: &SignInFlow, scanned: Option<&str>) -> El {
    let look = &w.look;
    let Some(SignInStep::Qr {
        title,
        hint,
        confirm,
        ..
    }) = flow
        .steps
        .iter()
        .find(|step| matches!(step, SignInStep::Qr { .. }))
    else {
        return el();
    };
    let square = match scanned {
        Some(_) => el()
            .size(184.0, 184.0)
            .radius(12.0)
            .fill(look.raised)
            .center()
            .child(text(tr("Scanned")).font(type_::TITLE).color(look.text)),
        None if w.qr.shown() => w.qr.view(184.0),
        None => el()
            .size(184.0, 184.0)
            .radius(12.0)
            .fill(look.raised)
            .center()
            .child(
                text(tr("Getting a code..."))
                    .font(type_::BODY)
                    .color(look.muted),
            ),
    };
    let (title, hint) = match scanned {
        Some(name) => (
            tr("Confirm on your phone"),
            i18n::fill(tr(confirm), &[&name]),
        ),
        None => (tr(title), tr(hint).to_owned()),
    };
    let caption = col()
        .grow(1.0)
        .shrink()
        .gap(8.0)
        .child(heading(look, title))
        .child(words(look, &hint));
    // The code is for another device's camera: above its words on a phone.
    if w.compact() {
        col().gap(16.0).items_center().child(square).child(caption)
    } else {
        row().gap(16.0).items_center().child(square).child(caption)
    }
}

/// The captcha, on the page at `page`, open in the browser, or on a
/// phone over the window.
pub(super) fn captcha(w: &Window, network: Network, page: &str) -> El {
    let look = &w.look;
    let page = page.to_owned();
    let (title, about) = if w.around.desktop().shows_pages() {
        (
            tr("Solve the captcha"),
            tr(
                "{} wants to check you're a person before it signs you in. Signing in finishes once the check is solved.",
            ),
        )
    } else {
        (
            tr("Solve the captcha in your browser"),
            tr(
                "{} wants to check you're a person before it signs you in. Icebreak opened the check in your browser; signing in finishes once it's solved.",
            ),
        )
    };
    col()
        .w_full()
        .gap(8.0)
        .child(heading(look, title))
        .child(words(look, &i18n::fill(about, &[&network.info().name])))
        .child(finger(
            w,
            button_with(
                look,
                "signin/captcha",
                tr("Open it again"),
                Kind::Plain,
                true,
                move |w| w.client.queue_open_url(page.clone()),
            ),
        ))
        .child(cancel(w))
}

pub(super) fn no_keyring(w: &Window, network: Network) -> El {
    let look = &w.look;
    col()
        .w_full()
        .gap(8.0)
        .child(heading(look, tr("No keyring is running")))
        .child(words(
            look,
            tr("Icebreak keeps your login in the system keyring, and none is running. It can keep it in a file that only your user can read instead."),
        ))
        .child(
            row()
                .gap(8.0)
                .child(button_with(
                    look,
                    "signin/file",
                    tr("Keep it in a file"),
                    Kind::Primary,
                    true,
                    move |w| fields::keep_in_file(w, network),
                ))
                .child(button(
                    look,
                    "signin/keyring",
                    tr("Set up a keyring"),
                    Kind::Plain,
                    Some(|w: &mut Window| w.dispatch(Action::Settings(SettingsAction::OpenKeyringGuide))),
                )),
        )
}
