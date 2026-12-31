//! Installing a plugin from its git address: the field, and how the fetch
//! stands. The review it ends in is `icebreak_rune_plugins_ui::review`.

use icebreak_plugins_ui::page::{Find, Request};
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};
use icebreak_rune_plugins_ui::WindowPlugins;
use icebreak_text::i18n::{fill, tr};
use rune::{El, EnterKeyHint, col, row, text, text_input};

pub(super) fn section(w: &Window, find: &Find) -> El {
    let look = &w.look;
    let field = text_input(&w.plugins_ui.address, type_::ROW)
        .key("settings/plugins/address")
        .label(tr("Plugin's git address"))
        .placeholder(tr("https://github.com/owner/plugin"), look.faint)
        .color(look.text)
        .grow(1.0)
        .min_w(0.0)
        .h(36.0)
        .align_y(rune::Align::Center)
        .px(10.0)
        .radius(6.0)
        .fill(look.field)
        // A long address scrolls inside it, clear of the button.
        .single_line()
        .enter_key_hint(EnterKeyHint::Go)
        .on_edit(|w: &mut Window| &mut w.plugins_ui.address)
        .on_submit(|w: &mut Window, _| look_up(w));
    let mut out =
        col()
            .w_full()
            .gap(6.0)
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(field)
                    .child(small_button(
                        look,
                        "settings/plugins/find",
                        tr("Find plugin"),
                        Kind::Primary,
                        look_up,
                    )),
            );
    let said = match find {
        Find::Idle | Find::Review(_) => None,
        Find::Fetching { step, .. } => Some((step.text().to_owned(), look.muted)),
        Find::Installing { name } => Some((fill(tr("Installing {}…"), &[name]), look.muted)),
        Find::Failed { error, .. } => Some((error.text(), look.danger)),
    };
    if let Some((words, color)) = said {
        out = out.child(
            text(words)
                .key("settings/plugins/find-state")
                .font(type_::SMALL)
                .color(color)
                .w_full()
                .wrap(),
        );
    }
    out
}

/// Reads the plugin at the address typed, unless one is already being read.
fn look_up(w: &mut Window) {
    let url = w.plugins_ui.address.text.trim().to_owned();
    let busy = w.plugins_ui.page.as_ref().is_some_and(|page| {
        matches!(
            page.find,
            Find::Fetching { .. } | Find::Review(_) | Find::Installing { .. }
        )
    });
    if !url.is_empty() && !busy {
        w.plugin_request(Request::Find { url });
    }
}
