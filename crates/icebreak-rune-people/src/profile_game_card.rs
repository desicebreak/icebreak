//! What a game shows of someone on their board: its name and icon, who they
//! are in it with a picture at the end, and their numbers, a goal or a few
//! things of theirs under it.

use icebreak_model::chat::{GameCard, GameCardUnder, GameItem, GameStat, ProfileWidget};
use icebreak_rune_kit::{look::type_, pictures::image_fit, window::Window};
use rune::{El, SurfaceFit, col, el, row, text};

use super::spread::grid;

const PAD: f32 = 16.0;
/// How tall the head is, which its picture fills.
const HEAD: f32 = 168.0;
/// The most of the card's width the picture takes.
const SHARE: f32 = 0.45;
const THUMB: f32 = 40.0;

pub(super) fn view(w: &Window, widget: &ProfileWidget, card: &GameCard, wide: f32) -> El {
    let look = &w.look;
    let mut name = row().w_full().gap(8.0).items_center();
    name = name.children(w.icon(card.icon.as_deref(), 20.0, 4.0));
    let mut words = col().grow(1.0).min_w(0.0).padding(PAD).gap(6.0).child(
        name.child(
            text(&widget.title)
                .font(type_::NAME)
                .color(look.text)
                .truncate()
                .shrink()
                .min_w(0.0),
        ),
    );
    if let Some(title) = &card.title {
        words = words.child(
            text(title)
                .font(type_::CARD)
                .color(look.text)
                .wrap()
                .pt(14.0),
        );
    }
    for line in &card.subtitles {
        words = words.child(text(line).font(type_::MENU).color(look.secondary).wrap());
    }
    let head = row()
        .w_full()
        .min_h(HEAD)
        .items_end()
        .child(words.h_full())
        .children(picture(w, card.picture.as_deref(), wide * SHARE));
    let mut out = col()
        .w_full()
        .radius(12.0)
        .clip_rounded(12.0)
        .fill(look.raised)
        .child(head);
    if let Some(under) = under(w, &card.under) {
        out = out
            .child(el().w_full().h(1.0).fill(look.line))
            .child(col().w_full().padding(PAD).child(under));
    }
    out
}

/// The picture at the head's height, or smaller where it would be much wider
/// than `most`.
fn picture(w: &Window, url: Option<&str>, most: f32) -> Option<El> {
    let picture = w.client.state().pictures.get(url?)?;
    let shape = picture.width.max(1) as f32 / picture.height.max(1) as f32;
    let width = (HEAD * shape).min(most);
    // One a little too wide loses its sides rather than leave a gap over it.
    let height = match width / shape {
        height if height < HEAD * 0.75 => height,
        _ => HEAD,
    };
    Some(image_fit(picture, SurfaceFit::Fill)?.size(width, height))
}

fn under(w: &Window, under: &GameCardUnder) -> Option<El> {
    match under {
        GameCardUnder::Nothing => None,
        GameCardUnder::Stats(stats) => {
            let cells = stats.iter().map(|stat| number(w, stat)).collect();
            (!stats.is_empty()).then(|| grid(cells, 3).gap(20.0))
        }
        GameCardUnder::Items(items) => {
            let cells = items.iter().map(|one| item(w, one)).collect();
            (!items.is_empty()).then(|| grid(cells, 2).gap(12.0))
        }
        GameCardUnder::Progress {
            goal,
            said,
            percent,
        } => {
            let look = &w.look;
            let done = f32::from(*percent);
            let bar = row()
                .w_full()
                .h(6.0)
                .radius(3.0)
                .clip_rounded(3.0)
                .fill(look.field)
                .child(el().h_full().grow(done).fill(look.accent))
                .child(el().h_full().grow(100.0 - done));
            let count = text(said).font(type_::MENU).color(look.text);
            let line = row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(item(w, goal).grow(1.0).min_w(0.0))
                .child(count);
            Some(col().w_full().gap(10.0).child(line).child(bar))
        }
    }
}

fn number(w: &Window, stat: &GameStat) -> El {
    let look = &w.look;
    col()
        .w_full()
        .min_w(0.0)
        .pr(8.0)
        .gap(2.0)
        .child(text(&stat.value).font(type_::NAME).color(look.text).wrap())
        .children(
            stat.label
                .as_ref()
                .map(|label| text(label).font(type_::SMALL).color(look.secondary).wrap()),
        )
}

fn item(w: &Window, item: &GameItem) -> El {
    let look = &w.look;
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(
            text(&item.name)
                .font(type_::MENU)
                .color(look.text)
                .truncate(),
        )
        .children(item.words.as_ref().map(|words| {
            text(words)
                .font(type_::SMALL)
                .color(look.secondary)
                .truncate()
        }));
    row()
        .w_full()
        .gap(10.0)
        .items_center()
        .children(w.icon(item.picture.as_deref(), THUMB, 8.0))
        .child(words)
}
