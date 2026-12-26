//! The actions on the card as its owner sees them.

use icebreak_text::i18n::tr;
use rune::{El, col, row, text};

use super::{
    EditorUi, Pop,
    card::{SHOP, link_with},
};
use icebreak_rune_kit::{
    icons,
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

/// The card's own actions: Message (which isn't on one's own card), the
/// shop and More.
pub(super) fn own_actions(w: &Window, ui: &EditorUi) -> El {
    let look = &w.look;
    let id = w.client.state().discord().user.clone().unwrap_or_default();
    let mut more = col().gap(4.0).child(small_button(
        look,
        "profile-editor/more",
        "…",
        Kind::Plain,
        |w| {
            let ui = &mut w.areas.profile.editor;
            ui.pop = (ui.pop != Some(Pop::More)).then_some(Pop::More);
        },
    ));
    if ui.pop == Some(Pop::More) {
        more = more.child(
            row()
                .key("profile-editor/copy-id")
                .role("button")
                .label(tr("Copy User ID"))
                .focusable(true)
                .w(170.0)
                .h(34.0)
                .px(10.0)
                .items_center()
                .radius(6.0)
                .fill(look.sidebar)
                .hover(look.hover)
                .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
                    w.areas.profile.editor.pop = None;
                    tx.copy(&id);
                })
                .child(text(tr("Copy User ID")).font(type_::ROW).color(look.text)),
        );
    }
    row()
        .gap(8.0)
        .items_start()
        .child(
            row()
                .key("profile-editor/message")
                .h(30.0)
                .px(10.0)
                .center()
                .radius(6.0)
                .fill(look.raised.alpha(0.5))
                .child(text(tr("Message")).font(type_::SMALL).color(look.muted)),
        )
        .child(link_with(
            look,
            "profile-editor/shop",
            tr("Shop"),
            SHOP,
            icons::draw(&icons::SHOP, 18.0, look.accent),
        ))
        .child(more)
}
