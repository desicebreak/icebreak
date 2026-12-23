//! The active video expanded to the whole window.

use icebreak_rune_kit::{
    look::{rgb, type_},
    pictures,
    widgets::{Kind, small_button},
    window::Window,
};
use icebreak_text::i18n::tr;
use rune::{El, SurfaceFit, col, el, row, text};

use super::{controls_bar, watched};

/// The words on the overlay's near-black, whatever the theme.
const ON_BLACK: u32 = 0xf2f3f5;

/// Full-window overlay when the user expands an active video attachment.
pub fn fullscreen_overlay(w: &Window) -> Option<El> {
    if !w.playback.fullscreen {
        return None;
    }
    let state = w.client.state();
    let video = state.video.as_ref().filter(|v| !v.audio)?;
    let file = state
        .messages
        .iter()
        .find(|m| m.item == video.item)
        .and_then(|m| m.attachments.get(video.index))?;
    let look = &w.look;
    let frame_pixels = w
        .playback
        .frame
        .as_ref()
        .filter(|(it, idx, _, _)| *it == video.item && *idx == video.index);
    let surface = if let Some((_, _, picture, _)) = frame_pixels {
        picture
            .fill(el(), SurfaceFit::Fit)
            .grow(1.0)
            .w_full()
            .min_h(0.0)
    } else if let Some(poster) = file
        .preview
        .as_ref()
        .and_then(|p| pictures::image_fit(p, SurfaceFit::Fit))
    {
        poster.grow(1.0).w_full().min_h(0.0)
    } else {
        el().grow(1.0).w_full().min_h(0.0).center().child(
            text(file.name.clone())
                .font(type_::TITLE)
                .color(rgb(ON_BLACK)),
        )
    };
    let pos_ms = frame_pixels
        .and_then(|(_, _, _, time)| *time)
        .or(video.played_ms)
        .unwrap_or(0);
    let bar = controls_bar(w, &video.item, video.index, file, video, pos_ms);
    let mut header = row().w_full().items_center().gap(8.0).child(
        text(file.name.clone())
            .font(type_::BODY)
            .color(rgb(ON_BLACK))
            .truncate()
            .grow(1.0),
    );
    if !w.client.state().preview {
        let (item, index, name) = (video.item.clone(), video.index, file.name.clone());
        let words = icebreak_text::i18n::fill(tr("Save {}"), &[&file.name]);
        header = header.child(
            small_button(
                look,
                "media/fullscreen-save",
                words.clone(),
                Kind::Plain,
                move |w| {
                    w.save_attachment(item.clone(), index, name.clone());
                },
            )
            .label(words),
        );
    }
    header = header.child(
        small_button(
            look,
            "media/fullscreen-close",
            tr("Exit full screen"),
            Kind::Plain,
            |w| w.playback.fullscreen = false,
        )
        .label(tr("Exit full screen")),
    );
    // Clear of a phone's status and navigation bars, which lie over the window.
    let [top, right, bottom, left] = w.mobile.layout().inset;
    let mut sheet = col()
        .w_full()
        .h_full()
        .pt(top + 20.0)
        .pr(right + 20.0)
        .pb(bottom + 20.0)
        .pl(left + 20.0)
        .gap(12.0)
        .child(header)
        .child(watched(w, surface))
        .child(bar);
    if let Some(err) = &video.error {
        sheet = sheet.child(text(err.clone()).font(type_::SMALL).color(look.danger));
    }
    Some(
        el().key("media/fullscreen-overlay")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(rgb(0x0b0c0e))
            .child(sheet),
    )
}
