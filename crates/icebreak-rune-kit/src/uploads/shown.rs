//! A staged picture opened large from its card, over the window.

use std::{path::PathBuf, sync::Arc};

use icebreak_model::chat::Picture;
use icebreak_text::i18n::tr;
use rune::{El, col, el, text};

use crate::{
    look::{rgb, type_},
    pictures,
    window::Window,
};

/// The side it's decoded to fit.
const LARGE: u32 = 2560;

/// The staged picture open.
pub struct Shown {
    pub path: PathBuf,
    name: String,
    /// None until it's decoded at this size; its card's shows meanwhile.
    pub large: Option<Arc<Picture>>,
}

impl Window {
    pub(super) fn show_staged(&mut self, path: PathBuf, name: String) {
        let runtime = self.client.runtime().clone();
        self.uploads.tray.shown = Some(Shown {
            path: path.clone(),
            name,
            large: None,
        });
        self.pump.preview_upload(&runtime, path, LARGE);
    }
}

/// A staged picture large over the window, until a press anywhere or Escape.
pub fn shown_overlay(w: &Window) -> Option<El> {
    let shown = w.uploads.tray.shown.as_ref()?;
    let decoded = w.uploads.thumbnails.get(&shown.path)?.as_ref()?;
    let picture = shown.large.as_ref().unwrap_or(&decoded.picture);
    let (width, height) = (decoded.size.0 as f32, decoded.size.1 as f32);
    let image = pictures::image(picture)?
        .key("upload/shown/picture")
        .aspect_fit(width / height.max(1.0))
        .max_w(width)
        .max_h(height)
        .radius(8.0)
        .label(&shown.name);
    let [top, right, bottom, left] = w.mobile.layout().inset;
    Some(crate::motion::layer(
        col()
            .key("upload/shown")
            .role("button")
            .label(tr("Close"))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .pt(top + 24.0)
            .pr(right + 24.0)
            .pb(bottom + 24.0)
            .pl(left + 24.0)
            .gap(12.0)
            .items_center()
            .fill(rgb(0x000000).alpha(0.85))
            .on_press(|w: &mut Window| w.uploads.tray.shown = None)
            .child(el().w_full().grow(1.0).min_h(0.0).center().child(image))
            .child(
                text(shown.name.clone())
                    .font(type_::ROW)
                    .color(rgb(0xffffff))
                    .truncate(),
            ),
    ))
}
