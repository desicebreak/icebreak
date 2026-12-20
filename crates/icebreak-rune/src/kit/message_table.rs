//! A message's table: columns of cells in a sideways scroll, so a wide one
//! is read by scrolling and doesn't squeeze the message. The parser keeps a
//! table to 50 rows and 12 columns; a larger one stays text.

use icebreak_core::rich::{Align, Inline, RichText, Table};
use rune::{El, TextStyle, col, el, row};

use super::rich_text::{Ctx, line};
use crate::window::Window;

pub(super) fn draw(w: &Window, ctx: &Ctx<'_>, rich: &RichText<'_>, table: &Table<'_>) -> El {
    let look = &w.look;
    let body = look.size.body();
    let header = TextStyle::new(body.size, 700.0);
    let columns = table.header.len();
    let mut strip = row().radius(6.0);
    for column in 0..columns {
        let align = table.align.get(column).copied().unwrap_or_default();
        let cell = |cells: &[Inline<'_>], font: TextStyle, fill| {
            let words = line(w, ctx, rich, cells, font, ctx.ink, false)
                .selectable(true)
                .px(10.0)
                .py(5.0);
            let mut cell = el().fill(fill).child(words);
            cell = match align {
                Align::Left => cell,
                Align::Center => cell.items_center(),
                Align::Right => cell.items_end(),
            };
            cell
        };
        let mut stack = col().child(cell(&table.header[column], header, look.raised));
        for (number, cells) in table.rows.iter().enumerate() {
            let empty = Vec::new();
            let fill = if number % 2 == 0 {
                look.chat
            } else {
                look.rail
            };
            stack = stack.child(cell(cells.get(column).unwrap_or(&empty), body, fill));
        }
        strip = strip.child(stack);
    }
    col()
        .key(format!("table/{}/{columns}x{}", ctx.item, table.rows.len()))
        .w_full()
        .scroll_x()
        .child(strip)
}
