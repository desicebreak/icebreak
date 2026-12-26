//! What someone says they're up to: the custom emoji it starts with as its
//! picture, then its words, on the one line under their name or whole on
//! their profile.

use icebreak_model::chat::CustomStatus;
use rune::{Color, El, TextStyle, el, row, text};

use crate::{
    discord::{emoji_picture, status_parts},
    look::type_,
    window::Window,
};
use icebreak_app_account::prelude::*;

const FACE: f32 = 14.0;

/// `status` on one line. Its emoji's picture is asked for once it shows.
pub fn view(w: &Window, status: &str, ink: Color) -> El {
    sized(w, status, ink, type_::SMALL)
}

/// The same line in `style`, for a list with larger text.
pub fn sized(w: &Window, status: &str, ink: Color, style: TextStyle) -> El {
    let (picture, words) = status_parts(status);
    let words = if words.contains(['\n', '\r']) {
        text(words.replace(['\n', '\r'], " "))
    } else {
        text(words)
    };
    let words = words.font(style).color(ink).truncate();
    // No wider than its words, so that right-to-left ones start at the left
    // too, beside whose they are.
    row()
        .min_w(0.0)
        .gap(4.0)
        .items_center()
        .children(picture.map(|picture| face(w, picture, FACE)))
        .child(words.shrink().min_w(0.0))
}

/// `status` over two lines at most, no wider than its words.
pub fn two_lines(w: &Window, status: &str, ink: Color, style: TextStyle) -> El {
    let (picture, words) = status_parts(status);
    row()
        .shrink()
        .min_w(0.0)
        .gap(4.0)
        // Level with the first line.
        .children(picture.map(|picture| row().pt(1.0).child(face(w, picture, FACE))))
        .child(
            text(words.trim().to_owned())
                .font(style)
                .color(ink)
                .shrink()
                .min_w(0.0)
                .wrap()
                .max_lines(2),
        )
}

/// The whole of `status`, over as many lines as it takes. An emoji alone is
/// drawn large.
pub fn whole(w: &Window, status: &str, ink: Color, style: TextStyle) -> El {
    let (picture, words) = status_parts(status);
    let line = row().w_full().gap(6.0);
    let line = match picture {
        Some(picture) if words.trim().is_empty() => return face(w, picture, 32.0),
        Some(picture) => line.child(face(w, picture, 18.0)),
        None => line,
    };
    line.child(
        text(words.to_owned())
            .font(style)
            .color(ink)
            .grow(1.0)
            .min_w(0.0)
            .wrap(),
    )
}

/// The account's own status as the lines here take it.
pub fn own(status: &CustomStatus) -> Option<String> {
    let words = status.text.trim();
    let emoji = match (&status.emoji, &status.emoji_id) {
        (Some(name), Some(id)) => Some(format!("<:{name}:{id}>")),
        (emoji, _) => emoji.clone(),
    };
    match (emoji, words.is_empty()) {
        (Some(emoji), true) => Some(emoji),
        (Some(emoji), false) => Some(format!("{emoji} {words}")),
        (None, false) => Some(words.to_owned()),
        (None, true) => None,
    }
}

/// An emoji by the picker's key, itself or a custom one's `name:id`, `side`
/// points square.
pub fn emoji(w: &Window, key: &str, side: f32) -> El {
    match key
        .rsplit_once(':')
        .and_then(|(_, id)| emoji_picture(id).filter(|_| !id.is_empty()))
    {
        Some(picture) => face(w, picture, side),
        None => text(key.to_owned())
            .font(TextStyle::new(side * 0.8, 400.0))
            .color(w.look.text),
    }
}

/// An emoji's picture, whose place is kept while it comes. One that went
/// from memory has another key, so it shows anew and is asked for again.
fn face(w: &Window, picture: String, side: f32) -> El {
    let image = w.icon(Some(&picture), side, 2.0);
    let gone = image.is_none() && !w.client.app.picture_requested(&picture);
    row()
        .key(if gone { "status/gone" } else { "status/face" })
        .size(side, side)
        .child(image.unwrap_or_else(|| el().size(side, side)))
        .on_visible(move |w: &mut Window, shown, _| {
            if shown {
                w.client.app.status_emoji_shown(&picture);
                let urls = w.missing(std::iter::once(picture.as_str()));
                w.load(urls);
            }
        })
}
