//! Full-window image viewer overlay for `AppState::viewer`.

use crate::areas::timeline::viewer_zoom::WindowViewerZoom;
use icebreak_core::{
    application::{Action, Viewer},
    i18n::tr,
};
use rune::{El, col, el, row, text};

use super::viewer_zoom;
use icebreak_rune_kit::widgets::{Kind, button, small_button};
use icebreak_rune_kit::{look::type_, pictures, window::Window};

pub fn view(w: &Window, viewer: &Viewer) -> El {
    let look = &w.look;
    let state = w.client.state();
    let message = state.messages.iter().find(|m| m.item == viewer.item);
    let file = message.and_then(|m| m.attachments.get(viewer.index));
    let image_count = message.map_or(0, |m| m.attachments.iter().filter(|a| a.image).count());
    let name = file.map_or("", |f| f.name.as_str());
    let drawn = w.areas.messages.zoom.drawn(&viewer.item, viewer.index);

    let content = match viewer.pictures.get(&viewer.index) {
        Some(Some(Ok(picture))) => pictures::image(picture)
            .map(|img| viewer_zoom::draw(img.max_w_full().max_h_full().radius(8.0), drawn))
            .unwrap_or_else(el),
        Some(Some(Err(error))) => text(*error).font(type_::ROW).color(look.danger),
        _ => {
            let preview = file
                .and_then(|f| f.preview.as_deref())
                .and_then(pictures::image)
                .map(|img| img.max_w_full().max_h_full().radius(8.0));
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

    let mut header = row()
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(8.0)
        .items_center()
        .child(
            text(name)
                .font(type_::NAME)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        );
    if image_count > 1 {
        header = header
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
    header = header.child(small_button(
        look,
        "viewer/zoom",
        if drawn.zoomed {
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
        header = header.child(small_button(
            look,
            "viewer/save",
            tr("Save"),
            Kind::Plain,
            move |w| w.save_attachment(item_id.clone(), index, file_name.clone()),
        ));
    }
    if let Some(url) = file.and_then(|f| f.url.as_deref()) {
        let link = url.to_owned();
        header = header.child(small_button(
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
    header = header.child(button(
        look,
        "viewer/close",
        tr("Close"),
        Kind::Plain,
        Some(|w| w.dispatch(Action::CloseImage)),
    ));

    col()
        .key("viewer")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(look.rail.alpha(0.92))
        .child(header)
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .padding(24.0)
                .child(viewer_zoom::room(drawn, content)),
        )
}
