//! The open conversation's header: its name, then the buttons for its call,
//! threads, notifications, pins, the people it holds, search and the inbox.
//! Each button's name is its label and its tooltip, as Discord's
//! toolbar words them.
use icebreak_model::capability::Capability;

use crate::search_filters::pick::WindowSearchFiltersPick;
use icebreak_app_state::{Action, MenuChoice, PickerAction, PlaceAction};
use icebreak_model::chat::ChatRoom;
use icebreak_rune_kit::theme_art::WindowThemeArt;
use icebreak_rune_nav::inbox::WindowInbox;
use icebreak_rune_people::{profile::WindowProfile, profile_panel};
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, Icon, Tx, el, row, text, text_input};

use icebreak_rune_kit::{icons, look::type_, widgets::with_presence, window::Window};

/// One of the conversation's actions: a button of the header, or on a phone
/// a row of the sheet that More opens, its name beside its icon.
fn tool(
    w: &Window,
    key: &'static str,
    icon: &'static Icon,
    label: &str,
    lit: bool,
    press: impl Fn(&mut Window, &mut Tx) + 'static,
) -> El {
    if !w.compact() {
        return button(w, key, icon, label, lit, press);
    }
    let look = &w.look;
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .w_full()
        .min_h(icebreak_rune_kit::mobile::TAP)
        .px(8.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .hover(look.hover)
        .child(icons::draw(icon, 20.0, look.secondary))
        .child(
            text(label.to_owned())
                .font(type_::MENU)
                .color(look.text)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        .on_press(press)
}

/// A header button: `icon` on its key, as the iced toolbar drew it, named
/// `label` (its tip and what a screen reader says), lit while its panel is
/// open, and what it does.
fn button(
    w: &Window,
    key: &'static str,
    icon: &'static Icon,
    label: &str,
    lit: bool,
    press: impl Fn(&mut Window, &mut Tx) + 'static,
) -> El {
    let look = &w.look;
    row()
        .key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .px(6.0)
        .h(32.0)
        .gap(6.0)
        .center()
        .radius(6.0)
        .hover(look.hover)
        .child(icons::draw(
            icon,
            20.0,
            if lit { look.text } else { look.secondary },
        ))
        .on_press(press)
}

/// What the search field says: where it looks, the server or the room.
fn search_label(w: &Window, room: &ChatRoom) -> String {
    let state = w.client.state();
    let place = state.search_place();
    let name = place
        .as_deref()
        .and_then(|place| state.servers.iter().find(|server| server.id == place))
        .map_or(room.name.as_str(), |server| server.name.as_str());
    i18n::fill(tr("Search {}"), &[&name])
}

/// The call buttons of a DM or group: join or start the voice call, and
/// start one with video. On a phone they stay in the bar, as Discord's do.
fn calls(w: &Window, room: &ChatRoom, out: &mut Vec<El>) {
    let state = w.client.state();
    let here = state.voice.room.as_deref() == Some(room.id.as_str());
    if !room.direct || !room.capabilities.contains(Capability::DmCalls) || room.request || here {
        return;
    }
    let going = !room.people.is_empty();
    let can = state.can_join_voice(&room.id);
    let id = room.id.clone();
    let label = if going {
        tr("Join Voice Call")
    } else {
        tr("Start Voice Call")
    };
    out.push(w.tapped(button(
        w,
        "conversation/call",
        &icons::PHONE,
        label,
        false,
        move |w, _| {
            if can {
                w.dispatch(Action::RequestJoinVoice(id.clone()));
            }
        },
    )));
    // No camera on a phone yet.
    let camera = !cfg!(any(target_os = "android", target_os = "ios"));
    if !going && camera {
        let id = room.id.clone();
        out.push(w.tapped(button(
            w,
            "conversation/video",
            &icons::VIDEO,
            tr("Start Video Call"),
            false,
            move |w, _| {
                if can {
                    w.dispatch(Action::StartVideoCall(id.clone()));
                }
            },
        )));
    }
}

/// A panel opens over the right column, so the ones it replaces close first.
pub fn close_side_panels(w: &mut Window) {
    if w.client.state().profile.is_some() {
        w.save_profile_note();
        w.dispatch(Action::CloseProfile);
    }
}

/// The same condition places the button and anchors its popover.
pub(super) fn offers_pins(room: &ChatRoom) -> bool {
    room.capabilities.contains(Capability::Pins) && !room.forum
}

/// The pins panel opens or closes.
pub fn toggle_pins(w: &mut Window) {
    let open = w.client.state().pins.is_some();
    if !open {
        close_side_panels(w);
    }
    w.dispatch(Action::ShowPins(!open));
}

/// The member list opens, or closes while it `showing`; a panel that covers
/// it closes first.
pub fn toggle_members(w: &mut Window, showing: bool) {
    let covered = w.client.state().profile.is_some()
        || w.client.state().pins.is_some()
        || w.client.state().search_shown().is_some();
    close_side_panels(w);
    if w.client.state().pins.is_some() {
        w.dispatch(Action::ShowPins(false));
    }
    if w.client.state().search_shown().is_some() {
        w.dispatch(Action::Place(PlaceAction::Search(String::new())));
    }
    w.roster.open = Some(covered || !showing);
}

/// The Inbox, lit while its panel is open.
pub fn inbox_tool(w: &Window) -> El {
    tool(
        w,
        "inbox/toggle",
        &icons::INBOX,
        tr("Inbox"),
        w.inbox_ui.open,
        |w, _| w.toggle_inbox(),
    )
}

/// The header of `room`, with the member list `members` showing or not.
pub fn bar(w: &Window, room: &ChatRoom, members: bool) -> El {
    let look = &w.look;
    let state = w.client.state();
    let glyph = if room.voice {
        &icons::VOICE
    } else if room.forum {
        &icons::FORUM
    } else if room.parent.is_some() {
        &icons::THREAD
    } else {
        &icons::HASH
    };
    let mut name = row()
        .key("conversation/name")
        .gap(8.0)
        .items_center()
        .min_w(0.0)
        .child(if room.direct {
            let face = icebreak_rune_kit::places::face_at(w, room, 24.0, look.chat);
            with_presence(face, look, 24.0, room.presence, look.chat)
        } else {
            icons::draw(glyph, 24.0, look.muted)
        })
        .child(
            text(room.name.clone())
                .font(type_::TITLE)
                .color(look.text)
                .truncate(),
        );
    // A group's name edits in place, as Discord's does.
    if state.discord().online && room.direct && room.person.is_none() {
        let id = room.id.clone();
        name = name
            .role("button")
            .label(tr("Edit Group"))
            .help(tr("Edit Group"))
            .focusable(true)
            .hover(look.hover)
            .on_press(move |w: &mut Window| {
                w.dispatch(Action::Place(PlaceAction::OpenGroupEdit(id.clone())));
            });
    }
    let mut tools: Vec<El> = Vec::new();
    if room.voice_chat() {
        let chat_open = state.voice_chat;
        let beside = super::conversation::chat_beside(w);
        let label = if beside {
            tr("Close chat")
        } else if chat_open {
            tr("Show voice channel")
        } else {
            tr("Open chat")
        };
        tools.push(tool(
            w,
            "voice/chat-toggle",
            if chat_open && !beside {
                &icons::VOICE
            } else {
                &icons::FORUM
            },
            label,
            chat_open,
            move |w, _| w.dispatch(Action::ShowVoiceChat(!chat_open)),
        ));
    }
    let mut called = Vec::new();
    calls(w, room, &mut called);
    if !w.compact() {
        tools.append(&mut called);
    }
    if state.threads_channel().is_some() {
        let open = state.thread_list().is_some();
        tools.push(tool(
            w,
            "threads/toggle",
            &icons::THREAD,
            tr("Threads"),
            open,
            move |w, _| w.dispatch(Action::Picker(PickerAction::ShowThreads(!open))),
        ));
    }
    if state
        .menu_choices(&room.id)
        .contains(&MenuChoice::ChannelNotifications)
    {
        let bell_open = w.areas.messages.bell;
        let label = if room.muted {
            tr("Notification settings, muted")
        } else {
            tr("Notification settings")
        };
        tools.push(tool(
            w,
            "notify/toggle",
            if room.muted {
                &icons::BELL_OFF
            } else {
                &icons::BELL
            },
            label,
            bell_open,
            |w, _| {
                w.areas.messages.bell = !w.areas.messages.bell;
                // A phone's sheet makes way for the bell's own.
                w.mobile.more_open = false;
            },
        ));
    }
    if offers_pins(room) {
        let open = state.pins.is_some();
        tools.push(tool(
            w,
            "pins/toggle",
            &icons::PIN,
            tr("Pinned messages"),
            open,
            |w, _| toggle_pins(w),
        ));
    }
    if state.discord().online
        && state
            .dm_that(|can| can.contains(Capability::GroupDms))
            .is_some()
        && room.direct
    {
        let label = if room.person.is_some() {
            tr("Add friends to DM")
        } else {
            tr("Add friends to the group")
        };
        let open = state.add_people.is_some();
        tools.push(tool(
            w,
            "people/add",
            &icons::USER_PLUS,
            label,
            open,
            move |w, _| {
                w.dispatch(if open {
                    Action::Place(PlaceAction::CloseAddPeople)
                } else {
                    Action::Place(PlaceAction::OpenAddPeople)
                });
            },
        ));
    }
    if state.lists_members() {
        let active = members && state.search_shown().is_none();
        let label = if active {
            tr("Hide member list")
        } else {
            tr("Show member list")
        };
        let mut toggle = tool(
            w,
            "members/toggle",
            &icons::USERS,
            label,
            active,
            move |w, _| toggle_members(w, members),
        );
        // A group's toggle counts its people, as the iced one did.
        if room.direct && room.members > 0 {
            toggle = toggle.child(
                text(room.members.to_string())
                    .font(type_::SMALL)
                    .color(look.secondary),
            );
        }
        tools.push(toggle);
    } else if room.direct && room.person.is_some() {
        let open = if w.compact() {
            state.profile.is_some()
        } else {
            profile_panel::open(w).is_some()
        };
        let dm = room.id.clone();
        let label = if open {
            tr("Hide profile")
        } else {
            tr("Show profile")
        };
        tools.push(tool(
            w,
            "profile/toggle",
            &icons::USER,
            label,
            open,
            move |w, _| {
                if !w.compact() {
                    profile_panel::toggle(w);
                } else if w.client.state().profile.is_some() {
                    w.save_profile_note();
                    w.dispatch(Action::CloseProfile);
                } else {
                    w.dispatch(Action::ShowDmProfile(dm.clone()));
                }
            },
        ));
    }
    // The compact layout shows the name beside Back, and the buttons in the
    // sheet that More opens.
    let title = w.compact().then(|| name.clone());
    let header = if title.is_some() {
        icebreak_rune_kit::mobile::tools(w)
    } else {
        row()
            .key("conversation/header")
            .w_full()
            .h(49.0)
            .pl(12.0)
            .pr(8.0)
            .gap(8.0)
            .items_center()
            .children(w.art_under(icebreak_themes::themes::package::art::ArtSurface::Header))
            .child(name)
            .child(el().grow(1.0))
    };
    let search = state.search_place().is_some().then(|| {
        let words = search_label(w, room);
        // A trailing action overlays the reserved padding. Replacing the
        // magnifier with Clear must not move any tool or the filter anchor.
        let action = if w.search_input.text.is_empty() {
            row()
                .key("search/magnifier")
                .role("button")
                .label(&words)
                .size(26., 26.)
                .center()
                .child(icons::draw(&icons::SEARCH, 16., look.secondary))
                .on_press(|_: &mut Window, tx: &mut Tx| tx.focus_when_shown("search/input", false))
        } else {
            super::chrome::search::clear(w)
        };
        let field = text_input(&w.search_input, type_::SMALL)
            .key("search/input")
            .label(&words)
            .placeholder(words, look.muted)
            .align_y(Align::Center)
            .color(look.text)
            .w_full()
            .h_full()
            .pl(10.)
            .pr(32.)
            .radius(8.0)
            .border(1., look.line)
            .fill(look.chat)
            .on_edit(|w: &mut Window| &mut w.search_input)
            .on_input_key(|w: &mut Window, event, tx| w.search_key(event, tx))
            .on_submit(|w: &mut Window, _| {
                let text = w.search_input.text.clone();
                w.run_search(text);
            });
        // The sheet's box has a line of its own, tall enough for a finger.
        let place = if w.compact() {
            row().w_full().h(40.)
        } else {
            row().w(244.).ml(4.0).shrink().min_w(96.).h(32.)
        };
        place.child(field).child(
            row()
                .absolute(0., 0.)
                .w_full()
                .h_full()
                .items_center()
                .justify_end()
                .pr(3.)
                .child(action),
        )
    });
    let (search, sheet_search) = if w.compact() {
        (None, search)
    } else {
        (search, None)
    };
    // The sheet's search is over its rows.
    let header = header
        .children(sheet_search)
        .children(tools)
        .children(search);
    // The title bar holds them while it shows Discord's parts (`view/title_bar.rs`).
    let header = if w.areas.titlebar.parts.get() {
        header
    } else {
        header.child(inbox_tool(w))
    };
    // The buttons plugins put at the end of the header, after Icebreak's.
    let header = w
        .plugin_header_buttons()
        .into_iter()
        .fold(header, |header, button| header.child(button));
    match title {
        Some(title) => icebreak_rune_kit::mobile::header(w, title, called, header),
        None => header,
    }
}
