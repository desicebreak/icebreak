//! Inline file previews. Never hand a covered spoiler to the renderer.

use icebreak_app_state::first_look::picture_size;
use icebreak_model::chat::file_size;
use icebreak_model::chat::{Attachment, Placement};
use icebreak_text::i18n::{self, tr};
use rune::{El, col, el, row, text};

use icebreak_rune_kit::widgets::{Kind, media_box, small_button};
use icebreak_rune_kit::{
    look::{Look, type_},
    pictures,
    window::Window,
};

pub fn view(w: &Window, item: &str, index: usize, file: &Attachment) -> El {
    let shown = within(w, item, index, file, f32::INFINITY);
    if covered(w, item, index, file) {
        return shown;
    }
    super::gif_star::over(w, item, index, file, shown)
}

/// Whether `file` is a spoiler nobody has opened.
fn covered(w: &Window, item: &str, index: usize, file: &Attachment) -> bool {
    file.spoiler && !w.revealed.contains(&format!("spoiler/{item}/{index}"))
}

/// [`view`], a picture at most `most` a side: the thumbnail beside a card's
/// text.
pub(super) fn within(w: &Window, item: &str, index: usize, file: &Attachment, most: f32) -> El {
    let look = &w.look;
    if covered(w, item, index, file) {
        return spoiler_card(look, &format!("spoiler/{item}/{index}"));
    }
    if file.video {
        return super::media_menu::attach(
            icebreak_rune_calls::playback::video_card(w, item, index, file),
            item,
            index,
            file,
        );
    }
    if file.audio {
        let card = icebreak_rune_calls::playback::audio_card(w, item, index, file);
        return super::media_menu::attach_where_shared(w, card, item, index, file);
    }
    if let Some((width, height)) = picture_size(file)
        && !file.preview_failed
        && (file.image || file.preview.is_some())
    {
        let scale = (most / width.max(height)).min(1.0);
        return picture(w, item, index, file, width * scale, height * scale);
    }
    if file.placement == Placement::Sticker {
        return text(i18n::fill(tr("Sticker: {}"), &[&file.name]))
            .font(type_::SMALL)
            .color(look.secondary)
            .truncate();
    }
    let card = file_card(look, item, index, file);
    super::media_menu::attach_where_shared(w, card, item, index, file)
}

/// `file`'s picture, `width` by `height`: its place while it's still to
/// come, so nothing moves as it does.
fn picture(w: &Window, item: &str, index: usize, file: &Attachment, width: f32, height: f32) -> El {
    let sticker = file.placement == Placement::Sticker;
    let kind = if sticker {
        pictures::Kind::Sticker
    } else {
        pictures::Kind::Gif
    };
    let image = file
        .preview
        .as_ref()
        .and_then(|picture| pictures::image_as(picture, kind));
    let mut el = match image {
        Some(image) => media_box(w, image, width, height),
        None if sticker => media_box(w, el(), width, height),
        None => media_box(w, el(), width, height).fill(w.look.raised),
    }
    .radius(8.0)
    .label(file.description.as_deref().unwrap_or(&file.name));
    if sticker {
        let subject = icebreak_rune_kit::emoji_card::Subject::Sticker {
            item: item.to_owned(),
            index,
        };
        el = el
            .key(format!("sticker/{item}/{index}"))
            .role("button")
            .focusable(true)
            .on_press(move |w: &mut Window| {
                icebreak_rune_kit::emoji_card::open(w, subject.clone());
            });
    } else if file.image {
        let item = item.to_owned();
        let place = icebreak_app_state::Ahead::Image {
            item: item.clone(),
            index,
        };
        el = icebreak_rune_nav::ahead::rested(el, place)
            .key(format!("image/{item}/{index}"))
            .role("button")
            .focusable(true)
            .on_press(move |w: &mut Window| {
                w.dispatch(icebreak_app_state::Action::ViewImage {
                    item: item.clone(),
                    index,
                });
            });
    }
    let el = super::media_menu::attach(el, item, index, file);
    // Discord marks a GIF in its corner while it holds still.
    let held = !pictures::plays(pictures::Kind::Gif) || w.pictures_held();
    if held && file.gif.is_some() && !sticker {
        return row().child(el).child(gif_badge(item, index));
    }
    el
}

fn spoiler_card(look: &Look, key: &str) -> El {
    let owned = key.to_owned();
    row()
        .key(key)
        .role("button")
        .label(tr("Spoiler"))
        .focusable(true)
        .max_w_full()
        .px(12.0)
        .py(10.0)
        .radius(8.0)
        .fill(look.raised)
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.revealed.insert(owned.clone());
        })
        .child(
            text(tr("Spoiler"))
                .font(type_::ROW)
                .color(look.secondary)
                .truncate(),
        )
}

/// A file's card is as wide as Discord's, however wide the timeline.
const FILE_WIDTH: f32 = 432.0;

fn file_card(look: &Look, item: &str, index: usize, file: &Attachment) -> El {
    let mut meta = col().grow(1.0).min_w(0.0).gap(2.0).child(
        text(file.name.clone())
            .font(type_::ROW)
            .color(look.text)
            .truncate(),
    );
    let size = file.size.map(file_size);
    let detail = match (file.image, file.preview_failed, size) {
        (true, true, Some(size)) => i18n::fill(tr("{} · Preview unavailable"), &[&size]),
        (true, true, None) => tr("Preview unavailable").to_owned(),
        (_, _, Some(size)) => size,
        _ => String::new(),
    };
    if !detail.is_empty() {
        meta = meta.child(text(detail).font(type_::SMALL).color(look.muted).truncate());
    }
    let mut card = row()
        .key(format!("attachment/{item}/{index}"))
        .w(FILE_WIDTH)
        .max_w_full()
        .px(12.0)
        .py(10.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .fill(look.raised)
        .child(meta);
    if file.placement != Placement::Sticker {
        let item_id = item.to_owned();
        let file_name = file.name.clone();
        card = card.child(small_button(
            look,
            format!("attachment/save/{item}/{index}"),
            tr("Save"),
            Kind::Plain,
            move |w| w.save_attachment(item_id.clone(), index, file_name.clone()),
        ));
    }
    card
}

/// The small GIF tag in a moving picture's corner.
fn gif_badge(item: &str, index: usize) -> El {
    row()
        .key(format!("gif-badge/{item}/{index}"))
        .absolute(6.0, 6.0)
        // The star takes its place under the pointer.
        .group_opacity(1.0, 0.0)
        .h(21.0)
        .px(4.5)
        .center()
        .radius(4.0)
        .fill(rune::Color::srgb(0x000000).alpha(0.6))
        .child(
            text(tr("GIF"))
                .font(rune::TextStyle::new(12.0, 700.0))
                .color(rune::Color::srgb(0xffffff))
                .key(format!("gif-badge-text/{item}/{index}")),
        )
}
