//! The call's volume track: a row of fill and rest the pointer drags,
//! with a mark at its middle and its value in words.

use std::rc::Rc;

use icebreak_audio::volume::MAX_PERCENT;
use rune::{Color, Drag, El, Phase, col, el, row, text};

use icebreak_rune_kit::{look::type_, window::Window};

/// Give 0–100% as much room as 100–400%. Each point of boost takes one
/// track unit, so each point below 100% takes three.
const MIDDLE: u32 = MAX_PERCENT as u32 - 100;

/// The track's end, for call volumes.
pub const VOLUME_END: u32 = 2 * MIDDLE;

pub fn position(percent: u32) -> u32 {
    if percent <= 100 {
        percent * MIDDLE / 100
    } else {
        MIDDLE + (percent - 100)
    }
}

pub fn percent(position: u32) -> u32 {
    if position <= MIDDLE {
        (position * 100 + MIDDLE / 2) / MIDDLE
    } else {
        100 + (position - MIDDLE)
    }
}

/// The track itself: the part up to `value` of `end` lit, a mark in `ink`
/// there, and the rest. `change` is called with the value under the pointer
/// and whether the drag ended.
pub fn track(
    w: &Window,
    key: String,
    label: &str,
    (value, end): (u32, u32),
    ink: Color,
    change: impl Fn(&mut Window, u32, bool) + 'static,
) -> El {
    let end = end.max(1);
    let value = value.min(end);
    let part = |share: u32| el().h(4.0).grow(share as f32).radius(2.0);
    row()
        .key(key)
        .role("slider")
        .label(label)
        .focusable(true)
        .w_full()
        .h(w.tap(18.0))
        .items_center()
        .on_drag(move |w: &mut Window, d: &mut Drag, _| {
            let at = (d.x / d.w.max(1.0)).clamp(0.0, 1.0);
            let value = (at * end as f32).round() as u32;
            change(w, value, d.phase == Phase::Up);
        })
        .child(
            row()
                .w_full()
                .h(18.0)
                .items_center()
                .child(part(value).fill(w.look.accent))
                .child(el().size(12.0, 12.0).radius(6.0).fill(ink))
                .child(part(end - value).fill(ink.alpha(0.25))),
        )
}

/// What a slider shows and does: `label`, `value` of `end` (`shown` in
/// words), and `change` called with the value and whether
/// it is the drag's last.
pub struct Slider {
    pub key: String,
    pub label: String,
    pub value: u32,
    pub end: u32,
    pub shown: String,
}

impl Slider {
    /// The track, which the arrow keys move too, each a fortieth of it.
    fn track(&self, w: &Window, change: impl Fn(&mut Window, u32, bool) + 'static) -> El {
        let (value, end) = (self.value, self.end);
        let step = (end / 40).max(1) as i32;
        let change = Rc::new(change);
        let stepped = change.clone();
        track(
            w,
            self.key.clone(),
            &self.label,
            (value, end),
            w.look.text,
            move |w, value, done| change(w, value, done),
        )
        .on_step(move |w: &mut Window, by, _| {
            let next = (value as i32 + by * step).clamp(0, end as i32);
            stepped(w, next as u32, true);
        })
    }

    /// The track and its value in words beside it, for a row that has its
    /// label already.
    pub fn line(self, w: &Window, change: impl Fn(&mut Window, u32, bool) + 'static) -> El {
        let track = self.track(w, change);
        row()
            .w(if w.compact() { 170.0 } else { 260.0 })
            .gap(10.0)
            .items_center()
            .child(el().grow(1.0).min_w(0.0).child(track))
            .child(
                row()
                    .w(40.0)
                    .justify_end()
                    .child(text(self.shown).font(type_::SMALL).color(w.look.secondary)),
            )
    }

    /// The label and the value over the track.
    pub fn view(self, w: &Window, change: impl Fn(&mut Window, u32, bool) + 'static) -> El {
        let look = &w.look;
        let track = self.track(w, change);
        let head = row()
            .w_full()
            .gap(8.0)
            .child(
                text(&self.label)
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .grow(1.0)
                    .truncate(),
            )
            .child(text(self.shown).font(type_::SMALL).color(look.muted));
        col().w_full().gap(4.0).child(head).child(track)
    }
}

/// A call volume at `percent`, shown as that.
pub fn volume(key: impl Into<String>, label: String, percent_now: u32) -> Slider {
    let percent_now = percent_now.min(u32::from(MAX_PERCENT));
    Slider {
        key: key.into(),
        label,
        value: position(percent_now),
        end: VOLUME_END,
        shown: format!("{percent_now}%"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_centers_normal_volume_and_keeps_saved_percentages() {
        let end = position(400);
        assert_eq!(
            [0, 1, 2, 3, 4].map(|i| percent(i * end / 4)),
            [0, 50, 100, 250, 400]
        );
        for percent_now in 0..=400 {
            assert_eq!(percent(position(percent_now)), percent_now);
        }
    }
}
