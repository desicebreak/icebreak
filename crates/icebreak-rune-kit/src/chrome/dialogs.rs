//! Dialogs over the window: the tip under Delete's question and the
//! question before removing a message's embeds.

use crate::icons;
use icebreak_app_state::Action;
use icebreak_text::i18n::tr;
use rune::{El, Span, col, rich, text};

use super::modal;
use crate::{look::type_, widgets::Kind, window::Window};

/// Discord's protip under Delete's question, "delete message" in bold.
pub fn delete_tip(w: &Window) -> El {
    let look = &w.look;
    col()
        .key("delete/tip")
        .w_full()
        .gap(2.0)
        .child(text(tr("Protip:")).font(type_::HEADING).color(look.accent))
        .child(sentence(w))
}

/// "You can hold down shift when clicking **delete message** to bypass
/// this confirmation entirely.", in one wrapping line.
fn sentence(w: &Window) -> El {
    let (before, bold, after) = (
        tr("You can hold down shift when clicking "),
        tr("delete message"),
        tr(" to bypass this confirmation entirely."),
    );
    let mut strong = Span::new(before.len(), before.len() + bold.len());
    strong.weight = Some(700.0);
    rich(format!("{before}{bold}{after}"), vec![strong])
        .font(type_::SMALL)
        .color(w.look.text)
        .wrap()
}

/// The question before removing a message's embeds for everyone.
pub fn suppress(w: &Window) -> El {
    let panel = modal::panel(
        w,
        "suppress",
        tr("Are you sure?"),
        vec![
            modal::words(
                w,
                tr("This will remove all embeds on this message for everyone."),
            ),
            text(tr("Hold shift when clearing embeds to skip this modal."))
                .font(type_::ROW)
                .color(w.look.muted)
                .wrap()
                .w_full(),
        ],
        modal::choice(
            w,
            "suppress",
            |w| w.areas.chrome.suppressing = None,
            tr("Remove All Embeds"),
            Kind::Primary,
            |w| {
                if let Some(item) = w.areas.chrome.suppressing.take() {
                    w.dispatch(Action::SuppressEmbeds(item));
                }
            },
        ),
    );
    modal::backdrop("suppress", panel, |w| w.areas.chrome.suppressing = None)
}

/// The × on an embed's card: asks first, unless Shift is held.
pub fn suppress_button(w: &Window, item: &str) -> El {
    let look = &w.look;
    let item = item.to_owned();
    rune::row()
        .key(format!("embed/suppress/{item}"))
        .role("button")
        .label(tr("Remove All Embeds"))
        .help(tr("Remove All Embeds"))
        .focusable(true)
        .size(20.0, 20.0)
        .center()
        .radius(10.0)
        .hover(look.hover)
        .child(rune::icon(&icons::X, 16.0).color(look.secondary))
        .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
            if tx.mods().shift {
                w.dispatch(Action::SuppressEmbeds(item.clone()));
            } else {
                w.areas.chrome.suppressing = Some(item.clone());
            }
        })
}

/// What an empty pins list adds: who can pin.
pub fn pin_tip(w: &Window) -> El {
    let look = &w.look;
    col()
        .key("pins/tip")
        .w_full()
        .min_h(100.0)
        .padding(12.0)
        .center()
        .fill(look.field)
        .gap(2.0)
        .child(text(tr("Protip:")).font(type_::HEADING).color(look.accent))
        .child(
            text(tr(
                "Users with the \"Pin Messages\" permission can pin a message from its context menu.",
            ))
            .font(type_::SMALL)
            .color(look.text)
            .wrap(),
        )
}
