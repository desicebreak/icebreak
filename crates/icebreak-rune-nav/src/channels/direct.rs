//! Navigation shortcuts and conversation details on the DM home.
use super::*;
use icebreak_app_state::{MenuChoice, PlaceAction};
use icebreak_rune_kit::widgets::{avatar, group_avatar};
use icebreak_text::i18n::fill;

pub(super) fn navigation(w: &Window) -> El {
    let state = w.client.state();
    let look = &w.look;
    let screen = state
        .selected
        .is_none()
        .then_some(state.dm_screen)
        .flatten();
    let pending = icebreak_rune_people::requests::waiting(state) as u64;
    let nav_row = |key: &str, label: &str, target: icebreak_app_state::DmScreen, badge: u64| {
        let active = screen == Some(target);
        let ink = if active { look.text } else { look.secondary };
        let icon = if target == icebreak_app_state::DmScreen::Friends {
            &icons::USERS
        } else {
            &icons::INBOX
        };
        let mut r = row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .w_full()
            .h(40.)
            .px(8.0)
            .gap(12.)
            .items_center()
            .radius(8.)
            .hover(look.hover)
            .on_press(move |w: &mut Window| {
                w.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(target)));
            })
            .child(icons::draw(icon, 20.0, ink))
            .child(
                text(label)
                    .font(rune::TextStyle::new(16.0, 500.0))
                    .color(ink)
                    .grow(1.0)
                    .truncate(),
            );
        if active {
            r = r.fill(look.active).hover(look.active);
        }
        if badge > 0 {
            r = r.child(count_pill(look, badge));
        }
        r
    };
    col()
        .w_full()
        .px(8.)
        .pt(8.)
        .child(nav_row(
            "dm/friends",
            tr("Friends"),
            icebreak_app_state::DmScreen::Friends,
            0,
        ))
        .child(nav_row(
            "dm/requests",
            tr("Message Requests"),
            icebreak_app_state::DmScreen::Requests,
            pending,
        ))
        .child(el().w_full().h(1.).my(12.).fill(look.line))
        .child(
            row()
                .w_full()
                .h(24.)
                .items_center()
                .pl(6.)
                .child(
                    text(tr("Direct Messages"))
                        .font(rune::TextStyle::new(12., 600.))
                        .color(look.secondary)
                        .grow(1.0)
                        .truncate(),
                )
                .child(
                    row()
                        .key("dm/new")
                        .role("button")
                        .label("New DM")
                        .focusable(true)
                        .size(24., 24.)
                        .center()
                        .radius(8.)
                        .hover(look.hover)
                        .on_press(|w: &mut Window| w.dispatch(Action::OpenNewDm))
                        .child(icons::draw(&icons::ADD, 16., look.secondary)),
                ),
        )
}

pub(super) fn face(w: &Window, room: &ChatRoom, open: bool) -> El {
    let ring = if open { w.look.active } else { w.look.sidebar };
    if let Some(group) = &room.group_avatars {
        return w
            .icon(room.avatar.as_deref(), 32., 16.)
            .unwrap_or_else(|| group_avatar(w, group, 32., ring));
    }
    avatar(
        w,
        room.avatar.as_deref(),
        &room.name,
        32.,
        room.presence,
        ring,
    )
}

pub(super) fn caption(w: &Window, room: &ChatRoom, ink: rune::Color, unread: bool) -> El {
    let look = &w.look;
    let name = text(&room.name)
        .font(rune::TextStyle::new(16., if unread { 600. } else { 500. }))
        .color(ink)
        .truncate();
    if !room.direct {
        return name.grow(1.);
    }
    let status = if room.person.is_none()
        && room
            .capabilities
            .contains(icebreak_model::capability::Capability::GroupDms)
    {
        Some(
            text(fill(tr("{} members"), &[&room.members]))
                .font(type_::SMALL)
                .color(look.secondary)
                .truncate(),
        )
    } else {
        room.activity
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| icebreak_rune_kit::status_text::view(w, s, look.secondary))
    };
    let Some(status) = status else {
        return name.grow(1.);
    };
    col()
        .grow(1.)
        .shrink()
        .min_w(0.)
        .child(name)
        .child(status.key("row/status"))
}

pub(super) fn close(w: &Window, room: &ChatRoom) -> Option<El> {
    let choices = w.client.state().menu_choices(&room.id);
    let group = room.person.is_none();
    let (choice, label) = if group {
        (MenuChoice::LeaveGroup, tr("Leave Group"))
    } else {
        (MenuChoice::CloseDm, tr("Close DM"))
    };
    if !choices.contains(&choice) {
        return None;
    }
    let id = room.id.clone();
    Some(
        row()
            .key("row/close")
            .role("button")
            .label(label)
            .help(label)
            .focusable(true)
            .size(24., 24.)
            .center()
            .radius(6.)
            .hover(w.look.active)
            .child(icons::draw(&icons::X, 16., w.look.secondary))
            .on_press(move |w: &mut Window| {
                w.dispatch(if group {
                    Action::Place(PlaceAction::AskLeaveGroup(id.clone()))
                } else {
                    Action::CloseDm(id.clone())
                });
            }),
    )
}
