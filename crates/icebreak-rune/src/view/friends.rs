//! The Friends and Requests screens on the DM home, in place of a
//! conversation. Visible rows load their avatars on demand.

use std::ops::Range;

use icebreak_core::{
    application::{Action, AppState, DmScreen},
    chat::{Blocked, Friend, Presence, RelationshipChange},
    i18n::{self, tr},
};
use rune::{El, GrowthSpec, ScrollSpec, TextEdit, col, el, row, text, text_input};

use super::kit::{Kind, avatar, line, small_button};
use crate::{look::type_, window::Window};

const ROW: f32 = 58.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FriendTab {
    #[default]
    Online,
    All,
    Blocked,
}

pub struct FriendsState {
    pub tab: FriendTab,
    pub filter: TextEdit,
    pub add_name: TextEdit,
    add_sent: bool,
    pub spam_open: bool,
}

impl Default for FriendsState {
    fn default() -> Self {
        Self {
            tab: FriendTab::Online,
            filter: TextEdit::new(""),
            add_name: TextEdit::new(""),
            add_sent: false,
            spam_open: false,
        }
    }
}

impl FriendsState {
    pub fn sync(&mut self, state: &AppState) {
        let sent = state
            .add_friend
            .as_ref()
            .is_some_and(|dialog| matches!(dialog.outcome, Some(Ok(_))));
        if sent && !self.add_sent {
            self.add_name = TextEdit::new("");
        }
        self.add_sent = sent;
    }
}

pub fn view(w: &Window, screen: DmScreen) -> El {
    match screen {
        DmScreen::Friends => friends_view(w),
        DmScreen::Requests => super::requests::view(w),
        DmScreen::Discover => discover_stub(w),
    }
}

fn discover_stub(w: &Window) -> El {
    let look = &w.look;
    col()
        .key("discover")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .fill(look.chat)
        .child(
            row()
                .w_full()
                .h(48.0)
                .px(16.0)
                .items_center()
                .child(text(tr("Discover")).font(type_::TITLE).color(look.text)),
        )
        .child(line(look))
}

fn friends_view(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let adding = state.add_friend.is_some();
    let tab_btn = |key: &str, label: &str, tab: FriendTab| {
        let active = !adding && w.friends.tab == tab;
        row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .px(10.0)
            .h(30.0)
            .center()
            .radius(6.0)
            .fill(if active { look.active } else { look.chat })
            .hover(look.hover)
            .child(text(label).font(type_::SMALL).color(if active {
                look.text
            } else {
                look.secondary
            }))
            .on_press(move |w: &mut Window| {
                if w.client.state().add_friend.is_some() {
                    w.dispatch(Action::CloseAddFriend);
                }
                w.friends.tab = tab;
            })
    };
    let mut header = row()
        .key("friends/header")
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(8.0)
        .items_center()
        .child(text(tr("Friends")).font(type_::TITLE).color(look.text))
        .child(tab_btn(
            "friends/tab-online",
            tr("Online"),
            FriendTab::Online,
        ))
        .child(tab_btn("friends/tab-all", tr("All"), FriendTab::All))
        .child(tab_btn(
            "friends/tab-blocked",
            tr("Blocked"),
            FriendTab::Blocked,
        ))
        .child(small_button(
            look,
            "friends/tab-pending",
            tr("Pending"),
            Kind::Plain,
            |w| w.dispatch(Action::OpenDmScreen(DmScreen::Requests)),
        ))
        .child(el().grow(1.0));
    if !state.preview {
        header = header.child(small_button(
            look,
            "friends/new-group-dm",
            tr("New Group DM"),
            Kind::Plain,
            |w| w.dispatch(Action::OpenNewDm),
        ));
    }
    if state.discord_user.is_some() {
        header = header.child(small_button(
            look,
            "friends/add-open",
            tr("Add Friend"),
            Kind::Primary,
            |w| {
                w.friends.add_name = TextEdit::new("");
                w.dispatch(Action::OpenAddFriend);
            },
        ));
    }
    let content = if let Some(dialog) = &state.add_friend {
        super::friends_extra::add_friend_view(w, dialog)
    } else {
        friends_list(w)
    };
    col()
        .key("friends")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .fill(look.chat)
        .child(header)
        .child(line(look))
        .child(content)
}

fn matching_friends<'a>(state: &'a AppState, tab: FriendTab, query: &str) -> Vec<&'a Friend> {
    let needle = query.trim().to_lowercase();
    state
        .friends
        .iter()
        .filter(|friend| {
            let online_ok = tab != FriendTab::Online
                || !matches!(friend.presence, None | Some(Presence::Offline));
            let query_ok = needle.is_empty() || friend.name.to_lowercase().contains(&needle);
            online_ok && query_ok
        })
        .collect()
}

fn matching_blocked<'a>(state: &'a AppState, query: &str) -> Vec<&'a Blocked> {
    let needle = query.trim().to_lowercase();
    state
        .discord_blocked
        .iter()
        .filter(|person| {
            needle.is_empty()
                || person.name.to_lowercase().contains(&needle)
                || person
                    .username
                    .as_deref()
                    .is_some_and(|u| u.to_lowercase().contains(&needle))
        })
        .collect()
}

fn friends_list(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let query = &w.friends.filter.text;
    let search = row().w_full().px(16.0).pt(12.0).child(
        text_input(&w.friends.filter, type_::ROW)
            .key("friends/search")
            .label(tr("Search"))
            .placeholder(tr("Search"), look.faint)
            .w_full()
            .padding(10.0)
            .fill(look.field)
            .radius(8.0)
            .color(look.text)
            .on_edit(|w: &mut Window| &mut w.friends.filter),
    );
    let (heading, body) = if w.friends.tab == FriendTab::Blocked {
        let list = matching_blocked(state, query);
        let count = list.len();
        let heading = i18n::fill(tr("Blocked — {}"), &[&count]);
        let body = if count == 0 {
            super::friends_extra::no_blocked(w, !query.trim().is_empty())
        } else {
            col()
                .key("friends/rows")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    count,
                    ROW,
                    |w: &Window, i| {
                        let items = matching_blocked(w.client.state(), &w.friends.filter.text);
                        items
                            .get(i)
                            .map_or_else(|| "".into(), |b| format!("blocked/{}", b.id).into())
                    },
                    |w: &Window, i| {
                        let items = matching_blocked(w.client.state(), &w.friends.filter.text);
                        items.get(i).map_or_else(el, |b| blocked_row(w, b))
                    },
                )
                .on_visible_rows(blocked_visible)
        };
        (heading, body)
    } else {
        let list = matching_friends(state, w.friends.tab, query);
        let count = list.len();
        let heading = match w.friends.tab {
            FriendTab::Online => format!("{} — {count}", tr("Online")),
            _ => format!("{} — {count}", tr("All Friends")),
        };
        let body = if count == 0 && state.friends.is_empty() {
            super::friends_extra::no_friends(w)
        } else if count == 0 {
            let empty = if !query.trim().is_empty() {
                tr("No friend's name matches that.")
            } else {
                tr("None of your friends are around right now.")
            };
            text(empty).font(type_::ROW).color(look.muted).padding(16.0)
        } else {
            col()
                .key("friends/rows")
                .w_full()
                .growth(GrowthSpec::default())
                .virtual_rows(
                    count,
                    ROW,
                    |w: &Window, i| {
                        let items = matching_friends(
                            w.client.state(),
                            w.friends.tab,
                            &w.friends.filter.text,
                        );
                        items
                            .get(i)
                            .map_or_else(|| "".into(), |f| format!("friend/{}", f.id).into())
                    },
                    |w: &Window, i| {
                        let items = matching_friends(
                            w.client.state(),
                            w.friends.tab,
                            &w.friends.filter.text,
                        );
                        items.get(i).map_or_else(el, |f| friend_row(w, f))
                    },
                )
                .on_visible_rows(friends_visible)
        };
        (heading, body)
    };
    let note = (w.friends.tab != FriendTab::Blocked)
        .then(|| super::friends_extra::blocked_note(w))
        .flatten()
        .map(|note| row().w_full().px(16.0).pt(12.0).child(note));
    let mut page = col().grow(1.0).min_h(0.0).w_full();
    if let Some(note) = note {
        page = page.child(note);
    }
    page.child(search)
        .child(
            row()
                .w_full()
                .px(16.0)
                .py(10.0)
                .child(text(heading).font(type_::HEADING).color(look.muted)),
        )
        .child(
            col()
                .key("friends/scroll")
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .px(8.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
}

fn friends_visible(w: &mut Window, range: Range<usize>) -> bool {
    if range.is_empty() || w.client.state().preview {
        return false;
    }
    let urls = {
        let items = matching_friends(w.client.state(), w.friends.tab, &w.friends.filter.text);
        let slice = items.get(range).unwrap_or_default();
        w.missing(slice.iter().filter_map(|f| f.avatar.as_deref()))
    };
    w.load(urls);
    false
}

fn blocked_visible(w: &mut Window, range: Range<usize>) -> bool {
    if range.is_empty() || w.client.state().preview {
        return false;
    }
    let urls = {
        let items = matching_blocked(w.client.state(), &w.friends.filter.text);
        let slice = items.get(range).unwrap_or_default();
        w.missing(slice.iter().filter_map(|b| b.avatar.as_deref()))
    };
    w.load(urls);
    false
}

fn presence_words(presence: Option<Presence>) -> &'static str {
    match presence {
        Some(Presence::DoNotDisturb) => tr("Do Not Disturb"),
        Some(Presence::Idle) => tr("Idle"),
        Some(Presence::Online | Presence::Mobile) => tr("Online"),
        _ => tr("Offline"),
    }
}

fn friend_row(w: &Window, friend: &Friend) -> El {
    let look = &w.look;
    let status = friend
        .activity
        .as_deref()
        .unwrap_or_else(|| presence_words(friend.presence))
        .replace('\n', " ");
    let dm_id = friend.id.clone();
    let msg_id = friend.id.clone();
    let prof_id = friend.id.clone();
    row()
        .role("button")
        .label(&friend.name)
        .focusable(true)
        .w_full()
        .h(ROW)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .radius(8.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window| w.dispatch(Action::MessagePerson(dm_id.clone())))
        .child(avatar(
            w,
            friend.avatar.as_deref(),
            &friend.name,
            36.0,
            friend.presence,
            look.chat,
        ))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(
                    text(&friend.name)
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(
                    text(status)
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .truncate(),
                ),
        )
        .child(small_button(
            look,
            format!("friend-msg/{}", friend.id),
            tr("Message"),
            Kind::Plain,
            move |w| w.dispatch(Action::MessagePerson(msg_id.clone())),
        ))
        .child(small_button(
            look,
            format!("friend-profile/{}", friend.id),
            tr("Profile"),
            Kind::Plain,
            move |w| {
                w.dispatch(Action::ShowFriendProfile {
                    user: prof_id.clone(),
                    large: false,
                });
            },
        ))
}

fn blocked_row(w: &Window, person: &Blocked) -> El {
    let look = &w.look;
    let id = person.id.clone();
    let mut details = col().grow(1.0).shrink().min_w(0.0).child(
        text(&person.name)
            .font(type_::NAME)
            .color(look.text)
            .truncate(),
    );
    if let Some(username) = &person.username {
        details = details.child(
            text(username)
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    row()
        .w_full()
        .h(ROW)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .radius(8.0)
        .child(avatar(
            w,
            person.avatar.as_deref(),
            &person.name,
            36.0,
            None,
            look.chat,
        ))
        .child(details)
        .child(small_button(
            look,
            format!("blocked-unblock/{}", person.id),
            tr("Unblock"),
            Kind::Plain,
            move |w| {
                w.dispatch(Action::ChangeRelationship {
                    user: id.clone(),
                    change: RelationshipChange::Unblock,
                    location: "Friends",
                });
            },
        ))
}
