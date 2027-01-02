//! Several of a list: those chosen as chips with an X, and a list to tick
//! more in.

use icebreak_app_state::AutoModInput;
use icebreak_rune_kit::{icons, look::type_, window::Window};
use icebreak_text::i18n::{fill, tr};
use rune::{El, col, row, text};

use super::send;
use crate::server_settings::Drop;

/// The most the open list takes of the page before it scrolls.
const TALLEST: f32 = 260.0;

pub(super) fn pick(
    w: &Window,
    drop: Drop,
    words: &str,
    all: &[(String, String)],
    chosen: &[String],
    flip: fn(String) -> AutoModInput,
) -> El {
    let look = &w.look;
    let key = drop.key();
    let open = w.server_settings_ui.open == Some(drop);
    let mut part = col().w_full().gap(8.0);
    if !chosen.is_empty() {
        let mut chips = row().w_full().gap(6.0).flex_wrap();
        for id in chosen {
            let name = all
                .iter()
                .find(|(known, _)| known == id)
                .map_or(tr("Unknown"), |(_, name)| name.as_str());
            let taken = id.clone();
            chips = chips.child(
                row()
                    .h(28.0)
                    .pl(10.0)
                    .pr(2.0)
                    .gap(4.0)
                    .items_center()
                    .radius(6.0)
                    .fill(look.raised)
                    .child(text(name.to_owned()).font(type_::SMALL).color(look.text))
                    .child(icons::ghost_button(
                        look,
                        format!("server-settings/{key}/chip/{id}"),
                        &icons::X,
                        &fill(tr("Remove {}"), &[&name]),
                        (24.0, 12.0),
                        look.secondary,
                        Some(move |w: &mut Window| w.dispatch(send(flip(taken.clone())))),
                    )),
            );
        }
        part = part.child(chips);
    }
    part = part.child(
        row()
            .key(format!("server-settings/{key}"))
            .role("button")
            .label(words)
            .focusable(true)
            .w_full()
            .h(40.0)
            .px(12.0)
            .items_center()
            .radius(6.0)
            .fill(look.field)
            .hover(look.hover)
            .on_press(move |w: &mut Window| {
                let ui = &mut w.server_settings_ui;
                ui.open = (ui.open != Some(drop)).then_some(drop);
            })
            .child(
                text(words.to_owned())
                    .font(type_::ROW)
                    .color(look.secondary)
                    .grow(1.0)
                    .truncate(),
            )
            .child(icons::draw(
                if open {
                    &icons::CHEVRON_UP
                } else {
                    &icons::CHEVRON_DOWN
                },
                16.0,
                look.muted,
            )),
    );
    if open {
        let mut list = col().w_full().padding(4.0).gap(2.0);
        for (id, name) in all {
            let ticked = chosen.contains(id);
            let id = id.clone();
            list = list.child(
                row()
                    .key(format!("server-settings/{key}/{id}"))
                    .role("checkbox")
                    .label(name.as_str())
                    .focusable(true)
                    .w_full()
                    .h(w.tap(34.0))
                    .px(10.0)
                    .gap(10.0)
                    .items_center()
                    .radius(4.0)
                    .hover(look.hover)
                    .on_press(move |w: &mut Window| w.dispatch(send(flip(id.clone()))))
                    .child(icons::checkbox(look, ticked))
                    .child(
                        text(name.clone())
                            .font(type_::ROW)
                            .color(look.text)
                            .grow(1.0)
                            .truncate(),
                    ),
            );
        }
        part = part.child(
            col()
                .key(format!("server-settings/{key}/list"))
                .w_full()
                .max_h(TALLEST)
                .radius(6.0)
                .fill(look.raised)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        );
    }
    part
}
