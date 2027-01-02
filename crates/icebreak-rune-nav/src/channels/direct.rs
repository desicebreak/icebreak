//! Navigation shortcuts and conversation details on the DM home.
use super::*;
use icebreak_app_state::{OverlayAction, PlaceAction};
use icebreak_rune_kit::widgets::{avatar, group_avatar, with_presence};
use icebreak_rune_people::members::{activity_line, animated, nameplate, tag_chip};
use icebreak_text::i18n::tr;
use icebreak_text::i18n::trn;

/// How far down the DM list still counts as at its top: six rows.
const NEAR_TOP: f32 = 264.0;

/// Another conversation is the list's first: a list scrolled down by a few
/// rows goes up to show it.
pub fn came_first(tx: &mut rune::Tx) {
    const LIST: &str = "sidebar/list";
    tx.read_scroll_offset(LIST, |_: &mut Window, at, tx| {
        if at.is_some_and(|at| (0.5..NEAR_TOP).contains(&at.offset[1])) {
            tx.scroll_to_y(LIST, 0.0);
        }
    });
}

pub(super) fn navigation(w: &Window) -> El {
    let state = w.client.state();
    let look = &w.look;
    let screen = state
        .chosen()
        .is_none()
        .then_some(state.dm_screen)
        .flatten();
    let pending = icebreak_rune_people::requests::waiting(state);
    let befriending = icebreak_rune_people::pending::incoming(state);
    let nav_row = |key: &str, label: &str, target: icebreak_app_state::DmScreen, badge: u64| {
        let active = screen == Some(target);
        let ink = if active { look.text } else { look.secondary };
        let icon = if target == icebreak_app_state::DmScreen::Friends {
            &icons::FRIENDS
        } else {
            &icons::MAIL
        };
        let mut r = row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .w_full()
            .h(38.)
            .px(8.0)
            .gap(12.)
            .items_center()
            .radius(8.)
            .hover(look.hover)
            .on_press(move |w: &mut Window| {
                w.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(target)));
            })
            .child(icons::draw(icon, 20.0, ink))
            .child(text(label).font(type_::ROW).color(ink).grow(1.0).truncate());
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
        .px(9.)
        .pt(8.)
        .child(
            col()
                .w_full()
                .gap(2.)
                .child(nav_row(
                    "dm/friends",
                    tr("Friends"),
                    icebreak_app_state::DmScreen::Friends,
                    befriending,
                ))
                .child(nav_row(
                    "dm/requests",
                    tr("Message Requests"),
                    icebreak_app_state::DmScreen::Requests,
                    pending,
                )),
        )
        .child(el().w_full().h(1.).my(12.).fill(look.line))
        .child(
            row()
                .w_full()
                .h(24.)
                .items_center()
                .pl(9.)
                .pr(5.)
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
                        .label(tr("New DM"))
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
    let mut face = avatar(w, room.avatar.as_deref(), &room.name, 32., None, ring);
    if w.prefs.decorations()
        && let Some(art) = w.icon(room.decoration.as_deref(), 40., 0.)
    {
        face = el()
            .size(32., 32.)
            .child(face)
            .child(art.key("row/decoration").absolute(-4., -4.));
    }
    with_presence(face, &w.look, 32., room.presence, ring)
}

/// A conversation's name with its person's server tag.
fn tagged(w: &Window, room: &ChatRoom, name: El) -> El {
    let Some(tag) = room.tag.as_ref().filter(|_| w.prefs.server_tags()) else {
        return name;
    };
    row()
        .min_w(0.)
        .items_center()
        .gap(6.)
        .child(name.shrink().min_w(0.))
        .child(tag_chip(w, tag).key("row/tag"))
}

/// Whether a conversation's row shows its person's colours and nameplate:
/// under the pointer and while it's open, as in Discord's list. The rest of
/// the list is one grey.
pub(super) fn lit(w: &Window, room: &ChatRoom, open: bool) -> bool {
    room.direct && (open || w.areas.server_admin.peek.row.as_deref() == Some(&room.id))
}

/// The nameplate's pictures, asked for as the pointer comes over `room`.
pub(crate) fn pointed(w: &mut Window, room: &str) {
    if !w.prefs.nameplates() {
        return;
    }
    let rooms = &w.client.state().rooms;
    let Some(plate) = rooms
        .iter()
        .find(|listed| listed.direct && listed.id == room)
        .and_then(|room| room.nameplate.clone())
    else {
        return;
    };
    let moving = w
        .prefs
        .flag("moving_cosmetics", true)
        .then(|| animated(&plate.picture))
        .flatten();
    let urls = w.missing(std::iter::once(&*plate.picture).chain(moving.as_deref()));
    w.load(urls);
}

/// `item`, `height` tall, over its person's nameplate while it's lit.
pub(super) fn plated(w: &Window, room: &ChatRoom, item: El, height: f32, open: bool) -> El {
    let Some(plate) = room
        .nameplate
        .as_ref()
        .filter(|_| lit(w, room, open) && w.prefs.nameplates())
    else {
        return item;
    };
    let ground = if open { w.look.active } else { w.look.sidebar };
    let moving = w.prefs.flag("moving_cosmetics", true);
    nameplate(w, plate, item, height, ground, moving)
}

pub(super) fn caption(
    w: &Window,
    room: &ChatRoom,
    ink: rune::Color,
    unread: bool,
    lit: bool,
) -> El {
    let look = &w.look;
    let size = if room.direct { 15. } else { 16. };
    let style = room
        .style
        .as_deref()
        .filter(|_| room.direct && w.prefs.name_styles());
    let under = if lit { look.secondary } else { look.muted };
    let type_style = rune::TextStyle::new(size, if unread { 600. } else { 500. });
    let name = icebreak_rune_kit::person_name::view(
        look,
        &room.name,
        style,
        type_style,
        ink,
        lit.then_some(look.sidebar),
    )
    .truncate();
    if !room.direct {
        return name.grow(1.);
    }
    let name = tagged(w, room, name);
    let status = if room.person.is_none()
        && room
            .capabilities
            .contains(icebreak_model::capability::Capability::GroupDms)
    {
        Some(
            text(trn("{n} member", "{n} members", room.members as usize))
                .font(type_::SMALL)
                .color(under)
                .truncate(),
        )
    } else {
        room.activity
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| activity_line(w, &room.activities, s, under))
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
    let state = w.client.state();
    let discord = room
        .network
        .info()
        .accounts
        .contains(icebreak_model::capability::AccountCapability::Friends)
        && room.direct
        && !state.preview
        && state.discord().user.is_some();
    let group = room.person.is_none();
    let allowed = discord && !room.request && (!group || state.discord().online);
    if !allowed {
        return None;
    }
    let label = if group {
        tr("Leave Group")
    } else {
        tr("Close DM")
    };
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
