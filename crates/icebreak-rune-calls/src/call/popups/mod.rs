//! What opens from the call's controls, above the control: the device
//! menus (with the microphone's level and noise suppression), the Go Live
//! menu, the soundboard and its volume, More Options, and the connection's
//! details; someone's volumes are `person.rs`.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{Action, MenuChoice, PlaceAction};
use icebreak_audio::meter::InputMeter;
use icebreak_model::voice::Command;
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

pub use icebreak_rune_kit::ui::call::Popup;
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    mobile,
    ui::settings::Section,
    widgets::line,
    window::Window,
};

pub mod device;
mod input_profile;
pub mod person;
pub mod route;
pub mod share;
mod share_view;
pub mod soundboard;
pub mod stream;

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
            // Out of a call nothing listens to the microphone.
            if popup == Popup::Input && w.client.state().voice.active() {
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
        Popup::Share => return icebreak_rune_kit::ui::call::open_share(w, popup.anchor()),
        Popup::Link => crate::call::details::read_link(w),
        Popup::SoundboardVolume | Popup::MoreOptions | Popup::Route => {}
    }
    w.areas.calls.popup = Some(popup);
}

/// [`open`] above `control` in place of the popup's own, such as the stage's
/// button for what the dock opens too.
pub fn open_above(w: &mut Window, popup: Popup, control: &'static str) {
    open(w, popup);
    let calls = &mut w.areas.calls;
    calls.popup_above = calls.popup.map(|_| control);
}

/// Whether `popup` is open above `control`.
pub fn shows_above(w: &Window, popup: Popup, control: &str) -> bool {
    let calls = &w.areas.calls;
    calls.popup == Some(popup) && calls.popup_above.unwrap_or(popup.anchor()) == control
}

pub fn close(w: &mut Window) {
    let calls = &mut w.areas.calls;
    if calls.popup == Some(Popup::Link) {
        calls.details.tab = crate::call::details::Tab::Connection;
    }
    calls.popup = None;
    calls.region_picker = None;
    calls.share = None;
    calls.popup_above = None;
    calls.listing = None;
    calls.soundboard_volume = None;
    calls.sound_search = rune::TextEdit::default();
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
            .filter(|share| share.listed())
            .map(|share| share::menu(w, share)),
        Popup::MoreOptions => more_options(w),
        Popup::SoundboardVolume => Some(device::soundboard_slider(w)),
        Popup::Soundboard => Some(soundboard::soundboard(w)),
        Popup::Link => Some(crate::call::details::card(w)),
        Popup::Route => route::menu(w),
    }) else {
        // What can be shared is still being listed: the menu shows once it's
        // all there, at its size, and a press before that cancels it.
        if popup == Popup::Share {
            out.push(backdrop("call/popup-backdrop"));
        }
        return;
    };
    // A phone has no room beside a control: each is a sheet from the bottom,
    // and a setting's choices one more over it.
    if w.compact() {
        out.push(mobile::bottom_sheet(w, "call/popup", content, close));
        if let Some(share) = &w.areas.calls.share
            && let Some(side) = share_view::side_choices(w, share)
        {
            out.push(mobile::bottom_sheet(w, "call/share-side", side, |w| {
                share::close_side(w);
            }));
        }
        return;
    }
    out.push(backdrop("call/popup-backdrop"));
    let above = w.areas.calls.popup_above.unwrap_or(popup.anchor());
    if let Some(share) = &w.areas.calls.share {
        // As tall as the window has room for, its sources scrolling.
        out.push(
            panel(&w.look, "call/popup", share::width(w, share), content).anchored_fit(
                above,
                rune::Side::Top,
                rune::Align::Start,
                6.0,
            ),
        );
    } else {
        out.push(panel(&w.look, "call/popup", popup.width(), content).above(above, 6.0));
    }
    if let Some(share) = &w.areas.calls.share
        && let Some(side) = share::side_list(w, share)
    {
        out.push(side);
    }
    out.extend(device::side(w));
}

/// A card of the call's popups, `width` wide.
pub fn panel(look: &Look, key: &str, width: f32, content: El) -> El {
    icebreak_rune_kit::motion::popover(
        col()
            .key(key)
            .w(width)
            .radius(8.0)
            .fill(look.raised)
            .border(1.0, look.line)
            .child(content),
        rune::Side::Top,
        rune::Align::Center,
    )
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
    w: &Window,
    key: impl Into<String>,
    label: &str,
    subtitle: Option<String>,
    ticked: Option<bool>,
    press: Option<impl Fn(&mut Window) + 'static>,
) -> El {
    let look = &w.look;
    // The chosen row's tick, and room for it on the others.
    let mark = ticked.map(|ticked| {
        let slot = el().size(16.0, 16.0);
        if ticked {
            slot.child(icons::draw(&icons::CHECK, 16.0, look.accent))
        } else {
            slot
        }
    });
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
        .min_h(w.tap(36.0))
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .items_center()
        .radius(6.0)
        .child(words);
    if let Some(mark) = mark {
        item = item.child(mark);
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
                w,
                "call/invite",
                tr("Invite to Voice"),
                None,
                None,
                Some(|w: &mut Window| {
                    let Some(room) = w.client.state().voice.room.clone() else {
                        return;
                    };
                    close(w);
                    w.dispatch(Action::Place(PlaceAction::OpenInvite(room)));
                }),
            ))
            .child(line(look));
    }
    rows = rows
        .child(popup_row(
            w,
            "call/grid-view",
            tr("Grid View"),
            None,
            Some(calls.focus.is_none()),
            Some(|w: &mut Window| {
                let grid = w.areas.calls.focus.is_none();
                crate::call::stage::focus_tile(w, grid.then_some(0));
            }),
        ))
        .child(popup_row(
            w,
            "call/own-camera",
            tr("Show My Own Camera"),
            None,
            Some(!calls.hide_own_camera),
            Some(|w: &mut Window| w.areas.calls.hide_own_camera ^= true),
        ))
        .child(popup_row(
            w,
            "call/non-video",
            tr("Show Non-Video Participants"),
            None,
            Some(!calls.hide_non_video),
            Some(|w: &mut Window| w.areas.calls.hide_non_video ^= true),
        ))
        .child(line(look))
        .child(popup_row(
            w,
            "call/voice-settings",
            tr("Voice & Video Settings"),
            None,
            None,
            Some(|w: &mut Window| {
                close(w);
                w.open_settings_on(Section::Voice);
            }),
        ));
    if let Some(room) = crate::call::details::region_room(w) {
        rows = rows.child(crate::call::details::region_picker(w, room));
    }
    Some(rows)
}
