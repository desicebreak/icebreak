//! What someone says they're up to, on the one line under their name: the
//! custom emoji it starts with as its picture, then its words.

use rune::{Color, El, TextStyle, el, row, text};

use crate::{discord::status_parts, look::type_, window::Window};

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
    let Some(picture) = picture else {
        return words;
    };
    // Its place is kept while the picture comes.
    let face = w
        .icon(Some(&picture), FACE, 2.0)
        .unwrap_or_else(|| el().size(FACE, FACE));
    row()
        .min_w(0.0)
        .gap(4.0)
        .items_center()
        .child(face)
        .child(words.shrink().min_w(0.0))
        .on_visible(move |w: &mut Window, shown, _| {
            if shown {
                let urls = w.missing(std::iter::once(picture.as_str()));
                w.load(urls);
            }
        })
}
