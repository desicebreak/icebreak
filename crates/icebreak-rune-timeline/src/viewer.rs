//! Full-window image viewer overlay for `AppState::viewer`.

use icebreak_app_state::{Action, Viewer};
use icebreak_model::chat::{ChatMessage, Picture};
use icebreak_text::i18n::tr;
use rune::{El, Tx, WakeKey, col, el, row, text};
use std::time::Duration;

mod bar;
mod strip;

use super::{media_menu, viewer_zoom};
use icebreak_rune_kit::ui::viewer_zoom::Loading;
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    pictures,
    window::Window,
};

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

/// How long an image is on its way before the viewer says so: most are here
/// sooner, and a note that comes and goes reads as a flicker.
const SAYS_SO: Duration = Duration::from_millis(400);
const WAKE: WakeKey = WakeKey::new(0x0076_6965_7701);

/// Each frame: true once the image shown has been on its way long enough to
/// say so.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let waits = w.client.state().viewer.as_ref().and_then(|viewer| {
        let here = matches!(viewer.pictures.get(&viewer.index), Some(Some(_)));
        (!here).then_some((viewer.request, viewer.index))
    });
    let loading = &mut w.areas.messages.zoom.loading;
    let Some(image) = waits else {
        *loading = None;
        return false;
    };
    match loading {
        Some(wait) if wait.image == image => {
            let said = wait.long;
            wait.long = tx.clock() >= wait.due;
            wait.long != said
        }
        _ => {
            *loading = Some(Loading {
                image,
                due: tx.clock() + SAYS_SO.as_secs_f64(),
                long: false,
            });
            tx.wake_after_key(WAKE, SAYS_SO);
            false
        }
    }
}

/// Why there is no image, in the middle of where it would be.
fn failed(look: &Look, why: &str) -> El {
    row()
        .key("viewer/failed")
        .max_w_full()
        .gap(8.0)
        .items_center()
        .child(icons::draw(&icons::TRIANGLE_ALERT, 20.0, look.danger))
        .child(
            text(why.to_owned())
                .font(type_::ROW)
                .color(look.danger)
                .min_w(0.0)
                .wrap(),
        )
}

pub fn view(w: &Window, viewer: &Viewer) -> El {
    let look = &w.look;
    let state = w.client.state();
    let message = state.message(&viewer.item);
    let drawn = w.areas.messages.zoom.drawn(&viewer.item, viewer.index);

    let content = match viewer.pictures.get(&viewer.index) {
        Some(Some(Ok(picture))) => sized(picture)
            .map(|img| viewer_zoom::draw(img, drawn))
            .unwrap_or_else(el),
        Some(Some(Err(error))) => failed(look, error),
        _ if w.areas.messages.zoom.loading.is_some_and(|wait| wait.long) => {
            text(tr("Loading the full image..."))
                .font(type_::ROW)
                .color(look.muted)
        }
        _ => el(),
    };

    let shut = bar::tool(w, "viewer/close", &icons::X, tr("Close"))
        .on_press(|w: &mut Window| w.dispatch(Action::CloseImage));

    let header = row()
        .w_full()
        .min_h(56.0)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .child(bar::sender(w, viewer, message))
        .children((!w.compact()).then(|| bar::buttons(w, viewer, drawn.zoomed())))
        .child(shut);
    let step = |key: &str, icon, label: &str, by: isize| {
        bar::tool(w, key, icon, label)
            .fill(look.raised)
            .on_press(move |w: &mut Window| w.dispatch(Action::StepImage(by)))
    };
    // Each side's arrow is as wide as the other, so the picture stays put.
    let steps = (images(message).len() > 1).then(|| {
        (
            step("viewer/prev", &icons::CHEVRON_LEFT, tr("Previous"), -1),
            step("viewer/next", &icons::CHEVRON_RIGHT, tr("Next"), 1),
        )
    });
    let (before, after) = steps.unzip();
    let strip = message.and_then(|message| strip::view(w, viewer, message));
    let (beside, under) = if strip::beside(w) {
        (strip, None)
    } else {
        (None, strip)
    };

    // The backdrop takes the whole window, and what's on it keeps clear of a
    // phone's status bar and home indicator. The desktop's insets are zero.
    let [top, right, bottom, left] = w.mobile.layout().inset;
    icebreak_rune_kit::motion::layer(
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
                row()
                    .grow(1.0)
                    .min_h(0.0)
                    .w_full()
                    .px(12.0)
                    .pb(if under.is_some() || w.compact() {
                        8.0
                    } else {
                        24.0
                    })
                    .gap(12.0)
                    .items_center()
                    .children(beside)
                    .children(before)
                    .child(icebreak_rune_kit::motion::dialog(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .h_full()
                            .on_secondary_press({
                                let (item, index) = (viewer.item.clone(), viewer.index);
                                move |w: &mut Window, press, tx: &mut Tx| {
                                    w.felt(tx);
                                    w.areas.messages.media = Some(media_menu::Menu {
                                        item: item.clone(),
                                        index,
                                        at: (press.x, press.y),
                                        video: false,
                                    });
                                }
                            })
                            .child(viewer_zoom::room(w, content)),
                    ))
                    .children(after),
            )
            .children(under.map(|strip| row().w_full().justify_center().pb(8.0).child(strip)))
            .children(w.compact().then(|| {
                // Under the thumb, where a phone's width has no room above.
                row()
                    .w_full()
                    .justify_center()
                    .px(12.0)
                    .pb(8.0)
                    .child(bar::buttons(w, viewer, drawn.zoomed()))
            }))
            .children(
                w.areas
                    .messages
                    .media
                    .as_ref()
                    .map(|menu| media_menu::view(w, menu)),
            ),
    )
}

/// Where the message's pictures are among its attachments.
fn images(message: Option<&ChatMessage>) -> Vec<usize> {
    let files = message.map_or(&[][..], |message| &message.attachments);
    (0..files.len()).filter(|at| files[*at].image).collect()
}
