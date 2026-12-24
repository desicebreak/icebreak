//! Full-window image viewer overlay for `AppState::viewer`.

use crate::viewer_zoom::WindowViewerZoom;
use icebreak_app_state::{Action, Viewer};
use icebreak_model::chat::Picture;
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

use super::viewer_zoom;
use icebreak_rune_kit::widgets::{Kind, button, small_button};
use icebreak_rune_kit::{look::type_, pictures, window::Window};

/// `picture` at its own size, shrunk into the room it's in. A picture has no
/// size of its own to Rune: with only a largest one it draws at 0×0.
fn sized(picture: &Picture) -> Option<El> {
    let picture_el = pictures::image(picture)?.key("viewer/picture");
    let (width, height) = (picture.width as f32, picture.height as f32);
    Some(
        picture_el
            .aspect_fit(width / height.max(1.0))
            .max_w(width)
            .max_h(height)
            .radius(8.0),
    )
}

pub fn view(w: &Window, viewer: &Viewer) -> El {
    let look = &w.look;
    let state = w.client.state();
    let message = state.messages.iter().find(|m| m.item == viewer.item);
    let file = message.and_then(|m| m.attachments.get(viewer.index));
    let image_count = message.map_or(0, |m| m.attachments.iter().filter(|a| a.image).count());
    let name = file.map_or("", |f| f.name.as_str());
    let drawn = w.areas.messages.zoom.drawn(&viewer.item, viewer.index);

    let content = match viewer.pictures.get(&viewer.index) {
        Some(Some(Ok(picture))) => sized(picture)
            .map(|img| viewer_zoom::draw(img, drawn))
            .unwrap_or_else(el),
        Some(Some(Err(error))) => text(*error).font(type_::ROW).color(look.danger),
        _ => {
            let preview = file.and_then(|f| f.preview.as_deref()).and_then(sized);
            match preview {
                Some(img) => col().center().gap(8.0).child(img).child(
                    text(tr("Loading the full image..."))
                        .font(type_::SMALL)
                        .color(look.muted),
                ),
                None => text(tr("Loading the full image..."))
                    .font(type_::ROW)
                    .color(look.muted),
            }
        }
    };

    let mut buttons = row().gap(8.0).items_center();
    if image_count > 1 {
        buttons = buttons
            .child(small_button(
                look,
                "viewer/prev",
                tr("Previous"),
                Kind::Plain,
                |w| w.dispatch(Action::StepImage(-1)),
            ))
            .child(small_button(
                look,
                "viewer/next",
                tr("Next"),
                Kind::Plain,
                |w| w.dispatch(Action::StepImage(1)),
            ));
    }
    buttons = buttons.child(small_button(
        look,
        "viewer/zoom",
        if drawn.zoomed() {
            tr("Zoom Out")
        } else {
            tr("Zoom In")
        },
        Kind::Plain,
        |w| w.viewer_toggle(),
    ));
    if file.is_some() {
        let item_id = viewer.item.clone();
        let index = viewer.index;
        let file_name = name.to_owned();
        buttons = buttons.child(small_button(
            look,
            "viewer/save",
            tr("Save"),
            Kind::Plain,
            move |w| w.save_attachment(item_id.clone(), index, file_name.clone()),
        ));
    }
    // A phone's own sheet, where there is one to open.
    if file.is_some() && w.can_share() {
        let item_id = viewer.item.clone();
        let index = viewer.index;
        let file_name = name.to_owned();
        buttons = buttons.child(small_button(
            look,
            "viewer/share",
            tr("Share"),
            Kind::Plain,
            move |w| w.share_attachment(item_id.clone(), index, file_name.clone()),
        ));
    }
    if let Some(url) = file.and_then(|f| f.url.as_deref()) {
        let link = url.to_owned();
        buttons = buttons.child(small_button(
            look,
            "viewer/open-link",
            tr("Open Link"),
            Kind::Plain,
            move |w| {
                w.dispatch(Action::CloseImage);
                w.leaving = Some(link.clone());
            },
        ));
    }
    buttons = buttons.child(button(
        look,
        "viewer/close",
        tr("Close"),
        Kind::Plain,
        Some(|w| w.dispatch(Action::CloseImage)),
    ));

    let title = text(name).font(type_::NAME).color(look.text).truncate();
    // A phone's width doesn't hold the name and the buttons on one line.
    let header = if w.compact() {
        col()
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(8.0)
            .child(title)
            .child(buttons.w_full().flex_wrap())
    } else {
        row()
            .w_full()
            .h(48.0)
            .px(16.0)
            .gap(8.0)
            .items_center()
            .child(title.grow(1.0))
            .child(buttons)
    };

    // The backdrop takes the whole window, and what's on it keeps clear of a
    // phone's status bar and home indicator. The desktop's insets are zero.
    let [top, right, bottom, left] = w.mobile.layout().inset;
    col()
        .key("viewer")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .pt(top)
        .pr(right)
        .pb(bottom)
        .pl(left)
        .fill(look.rail.alpha(0.92))
        // Beside the buttons and the picture's room.
        .on_press(|w: &mut Window| w.dispatch(Action::CloseImage))
        .child(header)
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .padding(24.0)
                .child(viewer_zoom::room(w, content)),
        )
}
