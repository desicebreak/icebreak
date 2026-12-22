//! Inline file previews. Never hand a covered spoiler to the renderer.

use icebreak_model::chat::file_size;
use icebreak_model::chat::{Attachment, Placement};
use icebreak_text::i18n::{self, tr};
use rune::{El, col, row, text};

use icebreak_rune_kit::widgets::{Kind, media_box, small_button};
use icebreak_rune_kit::{
    look::{Look, type_},
    pictures,
    window::Window,
};

pub fn view(w: &Window, item: &str, index: usize, file: &Attachment) -> El {
    let look = &w.look;
    if file.spoiler {
        let key = format!("spoiler/{item}/{index}");
        if !w.revealed.contains(&key) {
            return spoiler_card(look, &key);
        }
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
    if let Some(picture) = &file.preview
        && let Some(image) = pictures::image_as(
            picture,
            if matches!(file.placement, Placement::Sticker) {
                pictures::Kind::Sticker
            } else {
                pictures::Kind::Gif
            },
        )
    {
        let width = picture.width.max(1) as f32;
        let height = picture.height.max(1) as f32;
        let (max_w, max_h) = match file.placement {
            Placement::Thumbnail(_) => (80.0, 80.0),
            Placement::Sticker => (160.0, 160.0),
            _ => (400.0, 300.0),
        };
        let scale = (max_w / width).min(max_h / height).min(1.0);
        let mut el = media_box(w, image, width * scale, height * scale)
            .radius(8.0)
            .label(file.description.as_deref().unwrap_or(&file.name));
        if file.image {
            let item = item.to_owned();
            el = el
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
        if held && file.gif.is_some() && file.placement != Placement::Sticker {
            return row().child(el).child(gif_badge(item, index));
        }
        return el;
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
