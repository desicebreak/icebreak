//! Who and what someone shares with this account, on the full profile: under
//! each tab's page, or on a phone a tab for each, and the first of both under
//! what they're doing.

use icebreak_app_state::{Action, Navigation, OverlayAction, ProfileView};
use icebreak_model::chat::{Presence, Profile, ProfileFriend, ProfileServer};
use icebreak_text::i18n::tr;
use rune::{El, col, row, text};

use crate::{
    profile_full::{close, columns},
    spread::grid,
};
use icebreak_rune_kit::{
    form,
    look::{Look, type_},
    profile_look::{Tab, friend_found, mutuals_known, tab_label, tabs},
    widgets::{avatar, server_icon},
    window::Window,
};

/// The rows of each the Activity tab has room to name; the tabs have all.
const GLANCE: usize = 3;

/// The first of what's shared, under the activities.
pub(super) fn shared_glance(w: &Window, profile: &Profile) -> Vec<El> {
    let columns = columns(w, 220.0, 3);
    let most = columns * GLANCE;
    let servers = server_cells(w, profile.servers.iter().take(most));
    let friends = friend_cells(w, profile.friends.iter().take(most));
    [
        (tr("Mutual Servers"), servers),
        (tr("Mutual Friends"), friends),
    ]
    .into_iter()
    .filter(|(_, cells)| !cells.is_empty())
    .map(|(title, cells)| {
        col()
            .w_full()
            .pt(8.0)
            .gap(6.0)
            .child(text(title).font(type_::HEADING).color(w.look.muted))
            .child(grid(cells, columns))
    })
    .collect()
}

/// All that's shared, each under how many there are. The one whose count was
/// pressed on the card comes first.
pub(super) fn shared_sections(w: &Window, view: &ProfileView) -> Vec<El> {
    let profile = &view.profile;
    if !mutuals_known(view) {
        return Vec::new();
    }
    let mut sections: Vec<Tab> = tabs(w.client.state(), view)
        .into_iter()
        .filter(|tab| match tab {
            Tab::Friends => !profile.friends.is_empty(),
            Tab::Servers => !profile.servers.is_empty(),
            _ => false,
        })
        .collect();
    let asked = w.areas.profile.full.tab;
    sections.sort_by_key(|tab| Some(*tab) != asked);
    sections
        .into_iter()
        .map(|tab| {
            let list = if tab == Tab::Friends {
                friends_page(w, profile)
            } else {
                servers_page(w, profile)
            };
            col()
                .key(format!("profile-full/shared/{tab:?}"))
                .w_full()
                .pr(14.0)
                .gap(6.0)
                .child(
                    text(tab_label(tab, profile, true))
                        .font(type_::HEADING)
                        .color(w.look.muted),
                )
                .child(list)
        })
        .collect()
}

/// A mutual friend's or server's row; a press goes there.
fn list_row(
    look: &Look,
    key: String,
    face: El,
    name: &str,
    detail: Option<&str>,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    let mut words = col().grow(1.0).min_w(0.0).child(
        text(name.to_owned())
            .font(type_::ROW)
            .color(look.text)
            .truncate(),
    );
    if let Some(detail) = detail {
        words = words.child(
            text(detail.to_owned())
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    row()
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window| press(w))
        .child(face)
        .child(words)
}

pub(super) fn friends_page(w: &Window, profile: &Profile) -> El {
    let look = &w.look;
    let full = &w.areas.profile.full;
    let search = full.search.text.trim().to_lowercase();
    let mut list = col().w_full().gap(2.0);
    if profile.friends.len() > 8 {
        list = list.child(form::field(
            look,
            &full.search,
            "profile-full/search",
            tr("Search mutual friends"),
            tr("Search mutual friends"),
            |w| &mut w.areas.profile.full.search,
        ));
    }
    let found = profile.friends.iter();
    let found = found.filter(|friend| friend_found(&search, &friend.name));
    list.child(grid(friend_cells(w, found), columns(w, 220.0, 4)))
}

fn friend_cells<'a>(w: &Window, friends: impl Iterator<Item = &'a ProfileFriend>) -> Vec<El> {
    let look = &w.look;
    let state = w.client.state();
    let mut cells = Vec::new();
    for friend in friends {
        let presence = state
            .discord()
            .friends
            .iter()
            .find(|known| known.id == friend.id)
            .and_then(|known| known.presence)
            .filter(|presence| *presence != Presence::Offline);
        let id = friend.id.clone();
        cells.push(list_row(
            look,
            format!("profile-full/friend/{}", friend.id),
            avatar(
                w,
                friend.avatar.as_deref(),
                &friend.name,
                32.0,
                presence,
                look.chat,
            ),
            &friend.name,
            None,
            move |w| {
                w.dispatch(Action::ShowFriendProfile {
                    user: id.clone(),
                    large: true,
                });
            },
        ));
    }
    cells
}

pub(super) fn servers_page(w: &Window, profile: &Profile) -> El {
    let cells = server_cells(w, profile.servers.iter());
    grid(cells, columns(w, 220.0, 4))
}

fn server_cells<'a>(w: &Window, servers: impl Iterator<Item = &'a ProfileServer>) -> Vec<El> {
    let look = &w.look;
    let mut cells = Vec::new();
    for server in servers {
        let id = server.id.clone();
        let face = server_icon(w, server.icon.as_deref(), &server.name, 32.0);
        cells.push(list_row(
            look,
            format!("profile-full/server/{}", server.id),
            face,
            &server.name,
            server.nick.as_deref(),
            move |w| {
                close(w);
                w.dispatch(Action::Overlay(OverlayAction::Navigate(
                    Navigation::Server(id.clone()),
                )));
            },
        ));
    }
    cells
}
