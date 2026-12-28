//! Discord's question before leaving what was written: Back to editing, or
//! Exit, over the panel or form it's about.

use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

use crate::widgets::{Kind, button};
use crate::{
    look::{rgb, type_},
    window::Window,
};

/// The question, with keys under `prefix`: `{prefix}/leaving` is the card,
/// `{prefix}/stay` and `{prefix}/leave` its buttons.
pub fn leave_question(
    w: &Window,
    prefix: &str,
    stay: fn(&mut Window),
    leave: fn(&mut Window),
) -> El {
    let look = &w.look;
    crate::motion::layer(
        el().w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .fill(rgb(0x000000).alpha(0.55))
            .center()
            .child(crate::motion::dialog(
                col()
                    .key(format!("{prefix}/leaving"))
                    .w(w.card_width(440.0))
                    .max_w_full()
                    .padding(16.0)
                    .gap(10.0)
                    .radius(10.0)
                    .fill(look.sidebar)
                    .child(
                        text(tr("Are you sure you want to go?"))
                            .font(type_::TITLE)
                            .color(look.text),
                    )
                    .child(
                        text(tr("Any changes you made will be lost if you exit now."))
                            .font(type_::ROW)
                            .color(look.secondary)
                            .wrap(),
                    )
                    .child(
                        row()
                            .w_full()
                            .pt(6.0)
                            .gap(8.0)
                            .justify_end()
                            .child(button(
                                look,
                                &format!("{prefix}/stay"),
                                tr("Back to editing"),
                                Kind::Plain,
                                Some(stay),
                            ))
                            .child(button(
                                look,
                                &format!("{prefix}/leave"),
                                tr("Exit"),
                                Kind::Danger,
                                Some(leave),
                            )),
                    ),
            )),
    )
}
