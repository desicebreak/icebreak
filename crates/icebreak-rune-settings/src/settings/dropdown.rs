//! A setting with more choices than fit side by side: a field naming the one
//! in use, whose press opens the list of them under it.

use super::*;
use rune::{ScrollSpec, el, row};

/// The most of the list that shows before it scrolls.
const TALL: f32 = 300.0;

/// One of the choices: its element's key, and what it's called.
pub(super) struct Item<'a> {
    pub key: String,
    pub name: &'a str,
}

/// The field `id`, the `current` one's name in it or `none`'s without one.
/// `list` names it among the lists of which one is open at a time.
pub(super) fn view<'a>(
    w: &Window,
    id: &str,
    list: &'static str,
    items: impl IntoIterator<Item = Item<'a>>,
    current: Option<usize>,
    none: &str,
    pick: impl Fn(&mut Window, usize, &mut Tx) + Clone + 'static,
) -> El {
    let look = &w.look;
    let open = w.areas.settings.device_open == Some(list);
    let items: Vec<Item<'_>> = items.into_iter().collect();
    let name = current
        .and_then(|at| items.get(at))
        .map_or(none, |item| item.name);
    let field = row()
        .key(format!("{id}/field"))
        .role("combobox")
        .label(name)
        .focusable(true)
        .w_full()
        .h(w.tap(40.0))
        .px(12.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .fill(look.field)
        .border(1.0, if open { look.accent } else { look.line })
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            let ui = &mut w.areas.settings;
            ui.device_open = (ui.device_open != Some(list)).then_some(list);
        })
        .child(
            text(name)
                .font(type_::ROW)
                .color(look.text)
                .grow(1.0)
                .min_w(0.0)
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
        ));
    let out = col().w_full().gap(4.0).child(field);
    if !open {
        return out;
    }
    let options = items.into_iter().enumerate().map(|(at, item)| {
        let on = current == Some(at);
        let pick = pick.clone();
        row()
            .key(item.key)
            .role("option")
            .label(item.name)
            .focusable(true)
            .w_full()
            .h(w.tap(34.0))
            .px(10.0)
            .gap(8.0)
            .items_center()
            .radius(6.0)
            .fill(if on { look.active } else { look.field })
            .hover(look.hover)
            .on_press(move |w: &mut Window, tx: &mut Tx| {
                w.areas.settings.device_open = None;
                pick(w, at, tx);
            })
            .child(
                text(item.name)
                    .font(type_::ROW)
                    .color(look.text)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate(),
            )
            .child(if on {
                icons::draw(&icons::CHECK, 16.0, look.accent)
            } else {
                el()
            })
    });
    out.child(
        col()
            .key(format!("{id}/list"))
            .role("listbox")
            .w_full()
            .max_h(TALL)
            .padding(4.0)
            .gap(2.0)
            .radius(8.0)
            .fill(look.field)
            .border(1.0, look.line)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .children(options),
    )
}
