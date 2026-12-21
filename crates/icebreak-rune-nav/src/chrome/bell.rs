//! A room's notification settings, from the Unreads tab's bell.

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, PlaceAction};
use icebreak_model::chat::{Muting, NotificationChange, NotifyLevel};
use icebreak_text::i18n::tr;
use rune::{El, row, text};

use icebreak_rune_kit::chrome::modal;
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, small_button},
    window::Window,
};

/// A room's notification settings: its level and its mute.
pub fn bell(w: &Window, room: &str) -> Option<El> {
    let settings = w.client.app.notifications(room)?;
    let look = &w.look;
    let place = room.to_owned();
    let mut body = Vec::new();
    for level in [
        None,
        Some(NotifyLevel::All),
        Some(NotifyLevel::Mentions),
        Some(NotifyLevel::Nothing),
    ] {
        let label = match level {
            None => tr("Use server default"),
            Some(NotifyLevel::All) => tr("All messages"),
            Some(NotifyLevel::Mentions) => tr("Only @mentions"),
            Some(NotifyLevel::Nothing) => tr("Nothing"),
        };
        let place = place.clone();
        let chosen = settings.level == level;
        body.push(
            row()
                .key(format!(
                    "inbox/bell/level/{}",
                    level.map_or(0, |l| l as u8 + 1)
                ))
                .role("button")
                .label(label)
                .focusable(true)
                .w_full()
                .px(10.0)
                .h(34.0)
                .items_center()
                .radius(6.0)
                .fill(if chosen { look.active } else { look.raised })
                .hover(look.hover)
                .child(text(label).font(type_::ROW).color(look.text))
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Place(PlaceAction::ChangeNotifications {
                        place: place.clone(),
                        change: NotificationChange::Level(level),
                    }));
                }),
        );
    }
    let muted = settings.muted;
    let mute = if muted {
        tr("Unmute channel")
    } else {
        tr("Mute channel")
    };
    body.push(
        row()
            .key("inbox/bell/mute")
            .role("button")
            .label(mute)
            .focusable(true)
            .w_full()
            .px(10.0)
            .h(34.0)
            .items_center()
            .radius(6.0)
            .hover(look.hover)
            .child(text(mute).font(type_::ROW).color(look.text))
            .on_press(move |w: &mut Window| {
                w.dispatch(Action::Place(PlaceAction::ChangeNotifications {
                    place: place.clone(),
                    change: NotificationChange::Mute(if muted {
                        Muting::Off
                    } else {
                        Muting::Always
                    }),
                }));
            }),
    );
    let panel = modal::panel(
        w,
        "inbox/bell",
        tr("Notification Settings"),
        body,
        vec![small_button(
            look,
            "inbox/bell/close",
            tr("Close"),
            Kind::Plain,
            |w| w.areas.chrome.bell = None,
        )],
    );
    Some(modal::backdrop("inbox/bell", panel, |w| {
        w.areas.chrome.bell = None;
    }))
}
