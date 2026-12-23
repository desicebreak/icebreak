//! The banner over the conversation until this Matrix device is
//! verified: a recovery key verifies it, or verifying it in another
//! client and checking again.

use icebreak_app_state::Action;
use icebreak_model::network::Network;
use icebreak_text::i18n::tr;
use rune::{Align, El, TextEdit, col, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, button};
use icebreak_rune_kit::{
    look::{Look, type_},
    window::Window,
};

fn input(
    look: &Look,
    edit: &TextEdit,
    key: &str,
    label: &str,
    placeholder: &str,
    find: fn(&mut Window) -> &mut TextEdit,
) -> El {
    text_input(edit, type_::BODY)
        .key(key)
        .label(label)
        .placeholder(placeholder, look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(40.0)
        .px(12.0)
        .radius(8.0)
        .fill(look.field)
        .on_edit(find)
}

/// Recovers with the key typed; the key goes once it's on its way.
fn recover(w: &mut Window) {
    let key = w.areas.servers.sign_in.recovery.text.clone();
    let busy = w.client.state().busy;
    w.dispatch(Action::Recover(key));
    if !busy && w.client.state().busy {
        w.areas.servers.sign_in.recovery = TextEdit::new("").secure();
    }
}

/// Above the conversation until this Matrix device is verified: a recovery
/// key verifies it, or verifying it in another client and checking again.
pub fn verify_banner(w: &Window) -> Option<El> {
    let state = w.client.state();
    let account = state.primary();
    // Only a Matrix account has a device to verify.
    if state.preview
        || account.trusted
        || account.network != Network::Matrix
        || !icebreak_app_state::signs_in(Network::Matrix)
    {
        return None;
    }
    let look = &w.look;
    let open = !state.busy;
    Some(
        row()
            .key("verify/banner")
            .w_full()
            .padding(16.0)
            .gap(14.0)
            .fill(look.raised)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(8.0)
                    .child(
                        text(tr("Verify this device to send messages"))
                            .font(type_::NAME)
                            .color(look.text),
                    )
                    .child(
                        text(tr(
                            "Use your Matrix recovery key, or verify Icebreak in another client and check again.",
                        ))
                        .font(type_::ROW)
                        .color(look.secondary)
                        .wrap()
                        .w_full(),
                    )
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .items_center()
                            .child(
                                input(
                                    look,
                                    &w.areas.servers.sign_in.recovery,
                                    "verify/recovery",
                                    tr("Recovery key"),
                                    tr("Recovery key"),
                                    |w| &mut w.areas.servers.sign_in.recovery,
                                )
                                .on_submit(|w: &mut Window, _| recover(w))
                                .grow(1.0),
                            )
                            .child(button(
                                look,
                                "verify/recover",
                                tr("Recover"),
                                Kind::Primary,
                                open.then_some(recover),
                            ))
                            .child(button(
                                look,
                                "verify/check",
                                tr("Check again"),
                                Kind::Plain,
                                open.then_some(|w: &mut Window| w.dispatch(Action::RefreshTrust)),
                            )),
                    ),
            ),
    )
}
