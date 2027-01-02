//! What the pages of tiles share: as many columns as the page has room for,
//! the slots used and left, where files are dropped, and Delete's question.

use icebreak_rune_kit::form;
use icebreak_rune_kit::icons;
use icebreak_rune_kit::{
    look::{Look, type_},
    sheet,
    widgets::{Kind, button},
    window::Window,
};
use icebreak_text::i18n::{fill, tr};
use rune::{El, Icon, col, el, row, text};

use super::over;

pub(super) const GAP: f32 = 12.0;
/// The widest the slots' bar is.
const BAR: f32 = 420.0;

/// How many columns of at least `least` points `room` has, and how wide each
/// is then.
pub(super) fn columns(room: f32, least: f32, gap: f32) -> (usize, f32) {
    let count = (((room + gap) / (least + gap)) as usize).max(1);
    let between = (count - 1) as f32 * gap;
    (count, ((room - between) / count as f32).floor().max(0.0))
}

/// `tiles` side by side over the page's width, each at least `least` wide and
/// as tall as the tallest beside it.
pub(super) fn tiles(w: &Window, least: f32, tiles: Vec<El>) -> El {
    within(sheet::wide_room(w), least, tiles)
}

/// [`tiles`] in `room` points.
pub(super) fn within(room: f32, least: f32, tiles: Vec<El>) -> El {
    let (count, width) = columns(room, least, GAP);
    let mut rows = col().w_full().gap(GAP);
    let mut tiles = tiles.into_iter().peekable();
    while tiles.peek().is_some() {
        rows = rows.child(
            row().w_full().gap(GAP).children(
                tiles
                    .by_ref()
                    .take(count)
                    .map(|tile| tile.w(width).min_w(0.0)),
            ),
        );
    }
    rows
}

/// A tile's ground.
pub(super) fn tile(look: &Look, key: String) -> El {
    col()
        .key(key)
        .padding(12.0)
        .gap(8.0)
        .radius(8.0)
        .fill(look.raised)
}

/// How many slots are used and left: a title, the words and a bar.
pub(super) fn slots(look: &Look, title: &str, used: usize, all: usize) -> El {
    let share = (used as f32 / all.max(1) as f32).clamp(0.0, 1.0);
    let mut bar = row()
        .w_full()
        .max_w(BAR)
        .h(4.0)
        .radius(2.0)
        .clip_rounded(2.0)
        .fill(look.field);
    if share > 0.0 {
        bar = bar.child(el().grow(share).h_full().fill(look.accent));
    }
    if share < 1.0 {
        bar = bar.child(el().grow(1.0 - share));
    }
    col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .child(text(title.to_owned()).font(type_::TITLE).color(look.text))
                .child(
                    text(fill(
                        tr("{0} of {1} slots used, {2} left"),
                        &[&used, &all, &all.saturating_sub(used)],
                    ))
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .grow(1.0)
                    .truncate(),
                ),
        )
        .child(bar)
}

/// What an upload takes: the page's words beside the button, in one panel
/// that says so while files are over the window.
pub(super) struct Upload<'a> {
    pub icon: &'static Icon,
    pub title: &'a str,
    /// What a file must be.
    pub rules: &'a str,
    pub key: &'static str,
    pub label: &'a str,
    /// Why nothing may be uploaded, in the button's place.
    pub refused: Option<String>,
    pub press: fn(&mut Window),
}

pub(super) fn upload(w: &Window, upload: Upload<'_>) -> El {
    let look = &w.look;
    let over = w.server_settings_ui.dropping && upload.refused.is_none();
    let title = if over {
        tr("Drop to upload")
    } else {
        upload.title
    };
    let panel = row()
        .key("server-settings/drop")
        .w_full()
        .padding(16.0)
        .gap(16.0)
        .items_center()
        .radius(8.0)
        .border(1.0, if over { look.accent } else { look.line })
        .fill(look.raised);
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(text(title.to_owned()).font(type_::TITLE).color(look.text))
        .child(
            text(upload.rules.to_owned())
                .font(type_::CONTEXT)
                .color(look.secondary)
                .w_full()
                .wrap(),
        );
    let end = match upload.refused {
        Some(why) => text(why).font(type_::SMALL).color(look.secondary),
        None => button(
            look,
            upload.key,
            upload.label,
            Kind::Primary,
            Some(upload.press),
        ),
    };
    if w.compact() {
        return panel.child(words.child(row().pt(6.0).child(end)));
    }
    panel
        .child(icons::draw(upload.icon, 28.0, look.secondary))
        .child(words)
        .child(end)
}

/// Delete's question, over the settings.
pub(super) fn question(
    w: &Window,
    key: &str,
    title: &str,
    words: &str,
    cancel: fn(&mut Window),
    confirm: fn(&mut Window),
) -> El {
    let look = &w.look;
    let card = col()
        .key(format!("server-settings/{key}-dialog"))
        .w(w.card_width(420.0))
        .padding(20.0)
        .gap(14.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(look, title))
        .child(form::note(look, words))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(button(
                    look,
                    &format!("server-settings/{key}/cancel"),
                    tr("Cancel"),
                    Kind::Plain,
                    Some(cancel),
                ))
                .child(button(
                    look,
                    &format!("server-settings/{key}/confirm"),
                    title,
                    Kind::Danger,
                    Some(confirm),
                )),
        );
    over(look, card)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_fill_the_room_and_never_pass_it() {
        assert_eq!(columns(300.0, 340.0, GAP), (1, 300.0));
        let (count, width) = columns(3059.0, 340.0, GAP);
        assert_eq!(count, 8);
        assert!(width >= 340.0);
        assert!(count as f32 * width + (count - 1) as f32 * GAP <= 3059.0);
    }
}
