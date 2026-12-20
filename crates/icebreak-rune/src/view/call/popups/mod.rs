//! What opens from the call's controls, above the control: the device
//! menus (with the microphone's level and noise suppression), the Go Live
//! menu, the soundboard and its volume, More Options, and the connection's
//! details; someone's volumes are `person.rs`.

use icebreak_core::application::prelude::*;
use icebreak_core::{
    application::{Action, MenuChoice},
    i18n::tr,
    meter::InputMeter,
    voice::Command,
};
use rune::{El, col, el, row, text};

use crate::{
    look::{Look, type_},
    view::{kit::line, settings::Section},
    window::Window,
};

pub mod device;
pub mod person;
pub mod share;
mod share_view;
pub mod soundboard;

/// What opens from a control, above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popup {
    Input,
    Output,
    Share,
    Soundboard,
    SoundboardVolume,
    MoreOptions,
    /// The connection's details, from the signal.
    Link,
}

impl Popup {
    /// The control the popup opens above.
    fn anchor(self) -> &'static str {
        match self {
            Popup::Input => "voice/input",
            Popup::Output => "voice/output",
            Popup::Share => "voice/share",
            Popup::Soundboard | Popup::SoundboardVolume => "voice/soundboard",
            Popup::MoreOptions => "stage/more",
            Popup::Link => "voice/status",
        }
    }

    fn width(self) -> f32 {
        match self {
            Popup::Input | Popup::Output | Popup::SoundboardVolume => device::WIDTH,
            Popup::Share => share::WIDTH,
            Popup::Soundboard => soundboard::WIDTH,
            Popup::MoreOptions => 250.0,
            Popup::Link => crate::view::call::details::WIDTH,
        }
    }
}

/// Opens `popup`, or closes it on a second click.
pub fn open(w: &mut Window, popup: Popup) {
    if w.areas.calls.popup == Some(popup) {
        close(w);
        return;
    }
    close(w);
    match popup {
        Popup::Input | Popup::Output => {
            w.dispatch(Action::Voice(Command::Devices));
            if popup == Popup::Input {
                let microphone = w.client.state().voice.microphone.clone();
                w.areas.calls.meter = Some(InputMeter::start(microphone.as_deref()));
            }
        }
        Popup::Soundboard => {
            let pictures: Vec<String> = w
                .client
                .state()
                .voice
                .soundboard
                .iter()
                .flat_map(|groups| groups.iter())
                .flat_map(|group| &group.sounds)
                .filter_map(|sound| sound.picture.clone())
                .collect();
            if !pictures.is_empty() {
                w.dispatch(Action::LoadPictures(pictures));
            }
        }
        Popup::Share => {
            w.areas.calls.share = Some(share::Share::open(w));
        }
        Popup::Link => crate::view::call::details::read_link(w),
        Popup::SoundboardVolume | Popup::MoreOptions => {}
    }
    w.areas.calls.popup = Some(popup);
}

pub fn close(w: &mut Window) {
    let calls = &mut w.areas.calls;
    if calls.popup == Some(Popup::Link) {
        calls.details.tab = crate::view::call::details::Tab::Connection;
    }
    calls.popup = None;
    calls.region_picker = None;
    calls.share = None;
    calls.listing = false;
    calls.soundboard_volume = None;
    calls.meter = None;
    calls.person = None;
}

/// The popup open from a control: a card above it, and a backdrop under
/// the card closing it.
pub fn overlay(w: &Window, out: &mut Vec<El>) {
    let Some(popup) = w.areas.calls.popup else {
        return;
    };
    let Some(content) = (match popup {
        Popup::Input => Some(device::menu(w, true)),
        Popup::Output => Some(device::menu(w, false)),
        Popup::Share => w
            .areas
            .calls
            .share
            .as_ref()
            .map(|share| share::menu(w, share)),
        Popup::MoreOptions => more_options(w),
        Popup::SoundboardVolume => Some(device::soundboard_slider(w)),
        Popup::Soundboard => Some(soundboard::soundboard(w)),
        Popup::Link => Some(crate::view::call::details::card(w)),
    }) else {
        return;
    };
    out.push(backdrop("call/popup-backdrop"));
    out.push(panel(&w.look, "call/popup", popup.width(), content).above(popup.anchor(), 6.0));
    if let Some(share) = &w.areas.calls.share
        && let Some(side) = share::side_list(w, share)
    {
        out.push(side);
    }
}

/// A card of the call's popups, `width` wide.
pub fn panel(look: &Look, key: &str, width: f32, content: El) -> El {
    col()
        .key(key)
        .w(width)
        .radius(8.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .child(content)
}

/// A layer under a popup, closing it on a click beside it.
pub fn backdrop(key: &str) -> El {
    el().key(key)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .on_press(|w: &mut Window| close(w))
}

/// A row of a popup, lit under the pointer: `label`, what it chooses
/// beneath, a tick while `ticked`.
pub fn popup_row(
    look: &Look,
    key: impl Into<String>,
    label: &str,
    subtitle: Option<String>,
    ticked: Option<bool>,
    press: Option<impl Fn(&mut Window) + 'static>,
) -> El {
    let mark = match ticked {
        Some(true) => "✓",
        Some(false) => " ",
        None => "",
    };
    let mut words = col().grow(1.0).min_w(0.0).child(
        text(label)
            .font(type_::ROW)
            .color(if press.is_some() {
                look.text
            } else {
                look.muted
            })
            .truncate(),
    );
    if let Some(subtitle) = subtitle {
        words = words.child(
            text(subtitle)
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    let mut item = row()
        .key(key.into())
        .role("button")
        .label(label)
        .focusable(press.is_some())
        .w_full()
        .min_h(36.0)
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .items_center()
        .radius(6.0)
        .child(words);
    if !mark.is_empty() {
        item = item.child(text(mark).font(type_::ROW).color(look.accent));
    }
    if let Some(press) = press {
        item = item
            .hover(look.hover)
            .on_press(move |w: &mut Window| press(w));
    }
    item
}

/// More Options: the invitation, Grid View, the tiles shown, Voice & Video
/// Settings and, for a DM's call, its region.
fn more_options(w: &Window) -> Option<El> {
    let look = &w.look;
    let call = w.client.state().voice.room.as_deref()?;
    let calls = &w.areas.calls;
    let mut rows = col().w_full().padding(6.0).gap(2.0);
    if w.client
        .app
        .menu_choices(call)
        .contains(&MenuChoice::Invite)
    {
        rows = rows
            .child(popup_row(
                look,
                "call/invite",
                tr("Invite to Voice"),
                None,
                None,
                Some(|w: &mut Window| {
                    let Some(room) = w.client.state().voice.room.clone() else {
                        return;
                    };
                    close(w);
                    w.dispatch(Action::OpenInvite(room));
                }),
            ))
            .child(line(look));
    }
    rows = rows
        .child(popup_row(
            look,
            "call/grid-view",
            tr("Grid View"),
            None,
            Some(calls.focus.is_none()),
            Some(|w: &mut Window| {
                let grid = w.areas.calls.focus.is_none();
                crate::view::call::stage::focus_tile(w, grid.then_some(0));
            }),
        ))
        .child(popup_row(
            look,
            "call/own-camera",
            tr("Show My Own Camera"),
            None,
            Some(!calls.hide_own_camera),
            Some(|w: &mut Window| w.areas.calls.hide_own_camera ^= true),
        ))
        .child(popup_row(
            look,
            "call/non-video",
            tr("Show Non-Video Participants"),
            None,
            Some(!calls.hide_non_video),
            Some(|w: &mut Window| w.areas.calls.hide_non_video ^= true),
        ))
        .child(line(look))
        .child(popup_row(
            look,
            "call/voice-settings",
            tr("Voice & Video Settings"),
            None,
            None,
            Some(|w: &mut Window| {
                close(w);
                w.open_settings_on(Section::Voice);
            }),
        ));
    if let Some(room) = crate::view::call::details::region_room(w) {
        rows = rows.child(crate::view::call::details::region_picker(w, room));
    }
    Some(rows)
}
