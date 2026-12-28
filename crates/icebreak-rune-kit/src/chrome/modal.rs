//! A centred dialog over a dimmed window, shared by the chrome's dialogs.

use rune::{El, col, el, row, text};

use crate::{
    look::{rgb, type_},
    widgets::{Kind, button},
    window::Window,
};

/// `card` centred over a backdrop that dismisses with `dismiss` when pressed.
/// The card takes the presses on its own ground, which would otherwise reach
/// the backdrop.
pub fn backdrop(key: &str, card: El, dismiss: fn(&mut Window)) -> El {
    crate::motion::layer(
        el().key(format!("{key}/layer"))
            .w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .child(
                el().key(format!("{key}/backdrop"))
                    .w_full()
                    .h_full()
                    .absolute(0.0, 0.0)
                    .fill(rgb(0x000000).alpha(0.55))
                    .on_press(dismiss),
            )
            .child(
                el().w_full()
                    .h_full()
                    .center()
                    .child(crate::motion::dialog(card.on_press(|_: &mut Window| {}))),
            ),
    )
}

/// The dialog's panel: a title, its body and a row of buttons.
pub fn panel(w: &Window, key: &str, title: &str, body: Vec<El>, buttons: Vec<El>) -> El {
    let look = &w.look;
    let mut card = col()
        .key(key.to_owned())
        .w(w.card_width(440.0))
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(text(title.to_owned()).font(type_::TITLE).color(look.text));
    card = w.scrolling(card, key, body);
    let mut foot = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(el().grow(1.0))
        .children(buttons);
    if w.compact() {
        foot = foot.flex_wrap();
    }
    card.child(foot)
}

/// A paragraph of a dialog.
pub fn words(w: &Window, words: impl Into<String>) -> El {
    text(words.into())
        .font(type_::ROW)
        .color(w.look.secondary)
        .wrap()
        .w_full()
}

/// A confirm dialog's two buttons: Cancel and the action.
pub fn choice(
    w: &Window,
    key: &str,
    cancel: fn(&mut Window),
    act: &str,
    kind: Kind,
    run: fn(&mut Window),
) -> Vec<El> {
    vec![
        button(
            &w.look,
            &format!("{key}/cancel"),
            icebreak_text::i18n::tr("Cancel"),
            Kind::Plain,
            Some(cancel),
        ),
        button(&w.look, &format!("{key}/confirm"), act, kind, Some(run)),
    ]
}
