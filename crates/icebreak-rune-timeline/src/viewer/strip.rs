//! The message's pictures in small, each a press away: down the side of a
//! wide window, where a picture leaves room, and along the foot of a tall one.

use icebreak_app_state::{Action, Viewer};
use icebreak_model::chat::ChatMessage;
use icebreak_rune_kit::{icons, pictures, window::Window};
use icebreak_text::i18n::{self, tr};
use rune::{El, SurfaceFit, col, el, row};

const LARGEST: f32 = 72.0;
const SMALLEST: f32 = 26.0;
const GAP: f32 = 6.0;

/// The side that fits `count` of them in `room`, so none needs scrolling to.
fn side(room: f32, count: usize) -> f32 {
    ((room + GAP) / count.max(1) as f32 - GAP).clamp(SMALLEST, LARGEST)
}

/// Whether the strip stands at the side.
pub(super) fn beside(w: &Window) -> bool {
    let layout = w.mobile.layout();
    !layout.compact && layout.width > layout.height
}

/// None for a message with one picture.
pub(super) fn view(w: &Window, viewer: &Viewer, message: &ChatMessage) -> Option<El> {
    let images = super::images(Some(message));
    if images.len() < 2 {
        return None;
    }
    let look = &w.look;
    let layout = w.mobile.layout();
    let beside = beside(w);
    let room = if beside {
        // Less the bar and the padding under the picture.
        layout.height - 56.0 - 24.0
    } else {
        layout.width - 24.0
    };
    let side = side(room, images.len());
    let shown = images.iter().position(|at| *at == viewer.index)?;
    let strip = if beside { col() } else { row() };
    let mut strip = strip.key("viewer/strip").gap(GAP).center();
    for (at, index) in images.iter().copied().enumerate() {
        let file = &message.attachments[index];
        let (at_word, all) = ((at + 1).to_string(), images.len().to_string());
        let label = i18n::fill(tr("Picture {} of {}"), &[&at_word, &all]);
        let lit = at == shown;
        let inner = side - 6.0;
        // A covered picture stays so until it's the one shown.
        let image = file
            .preview
            .as_ref()
            .filter(|_| !file.spoiler || lit)
            .and_then(|picture| pictures::still(picture, SurfaceFit::Fill))
            .unwrap_or_else(|| {
                let icon = if file.spoiler {
                    &icons::EYE_OFF
                } else {
                    &icons::IMAGE
                };
                el().center().fill(look.raised).child(icons::draw(
                    icon,
                    (inner * 0.4).min(20.0),
                    look.secondary,
                ))
            })
            .size(inner, inner)
            .radius(6.0);
        let by = at as isize - shown as isize;
        strip = strip.child(
            el().key(format!("viewer/thumb/{index}"))
                .role("button")
                .label(&label)
                .help(&file.name)
                .focusable(true)
                .size(side, side)
                .center()
                .radius(8.0)
                .border(2.0, if lit { look.accent } else { look.line })
                .hover(look.hover)
                .child(image)
                .on_press(move |w: &mut Window| {
                    if by != 0 {
                        w.dispatch(Action::StepImage(by));
                    }
                }),
        );
    }
    Some(strip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_pictures_fit_the_room() {
        for room in [366.0, 720.0, 1360.0] {
            let side = side(room, 10);
            assert!(side * 10.0 + GAP * 9.0 <= room, "{side} in {room}");
        }
        assert_eq!(side(1360.0, 2), LARGEST);
    }
}
