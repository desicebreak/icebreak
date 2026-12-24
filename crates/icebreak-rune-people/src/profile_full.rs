//! The full profile: the card down its left, and on the right the tabs,
//! Board, Activity, Wishlist and what's shared, each with Discord's words
//! while it's empty and rows the shape of what's coming while Discord
//! hasn't said.

use crate::profile::WindowProfile;
use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, Navigation, OverlayAction, ProfileTab, ProfileView};
use icebreak_model::chat::{Presence, Profile, Wishlist};
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, TextEdit, col, el, row, text};

use super::{
    profile,
    profile_tabs::{activity_cards, board_cards, note, recent, wishlist_cards},
};
use icebreak_rune_kit::{
    form,
    profile_kit::{self, modal_within},
    profile_look,
    profile_look::{Tab, friend_found, mutuals_known, tab_label, tabs, wishlist_note},
    widgets::{Kind, avatar, line, small_button},
};
use icebreak_rune_kit::{
    look::{Look, type_},
    window::Window,
};

/// The full profile's size with room to spare, and the window left around it
/// without.
const MOST: (f32, f32) = (1200.0, 860.0);
const AROUND: f32 = 48.0;

/// How large the full profile is in the window, and its card in it.
fn size(w: &Window) -> (f32, f32, f32) {
    let layout = w.mobile.layout();
    let bar = w.areas.titlebar.height.get();
    let width = (layout.width - 2.0 * AROUND).min(MOST.0).max(0.0);
    let height = (layout.height - bar - 2.0 * AROUND).min(MOST.1).max(0.0);
    (width, height, (width * 0.3).clamp(280.0, 340.0))
}

fn shown(w: &Window, view: &ProfileView) -> Tab {
    let all = tabs(w.client.state(), view);
    w.areas
        .profile
        .full
        .tab
        .filter(|tab| all.contains(tab))
        .unwrap_or(all[0])
}

fn asked_of(tab: Tab) -> Option<ProfileTab> {
    match tab {
        Tab::Board => Some(ProfileTab::Board),
        Tab::Activity => Some(ProfileTab::Activity),
        Tab::Wishlist => Some(ProfileTab::Wishlist),
        Tab::Friends | Tab::Servers => None,
    }
}

/// Asks Discord for what a tab shows when it first opens, and lets go of
/// what the full profile held once it closes. True when something changed.
pub fn sync(w: &mut Window) -> bool {
    let Some(view) = w.client.state().profile.clone().filter(|view| view.large) else {
        let full = &mut w.areas.profile.full;
        let had = full.asked.is_some() || full.tab.is_some();
        full.asked = None;
        full.tab = None;
        full.expanded.clear();
        full.search = TextEdit::default();
        return had;
    };
    let tab = shown(w, &view);
    let key = (view.profile.id.clone(), tab);
    if w.areas.profile.full.asked.as_ref() == Some(&key) {
        return false;
    }
    if w.areas.profile.full.asked.as_ref().map(|asked| &asked.0) != Some(&key.0) {
        w.areas.profile.full.expanded.clear();
    }
    w.areas.profile.full.asked = Some(key);
    if let Some(asked) = asked_of(tab) {
        w.dispatch(Action::OpenProfileTab(asked));
    }
    true
}

fn close(w: &mut Window) {
    w.save_profile_note();
    w.profile_confirm = None;
    w.dispatch(Action::CloseProfile);
}

/// Escape closes the full profile.
pub fn escape(w: &mut Window) -> bool {
    if !w
        .client
        .state()
        .profile
        .as_ref()
        .is_some_and(|view| view.large)
    {
        return false;
    }
    close(w);
    true
}

/// The full profile on a phone: Close over one column that scrolls, the
/// person's card above the tabs.
fn compact(w: &Window, banner: El, details: El, heads: El, page: El) -> El {
    let look = &w.look;
    let card = col()
        .key("profile-full/card")
        .w_full()
        .fill(look.sidebar)
        .radius(12.0)
        .clip_rounded(12.0)
        .child(banner)
        .child(details);
    let head = row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .justify_end()
        .child(small_button(
            look,
            "profile-full/close",
            tr("Close"),
            Kind::Plain,
            close,
        ));
    let scrolled = col()
        .key("profile-full/page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            col()
                .w_full()
                .padding(12.0)
                .gap(12.0)
                .child(card)
                .child(heads)
                .child(line(look))
                .child(page),
        );
    let body = col().w_full().grow(1.0).min_h(0.0);
    profile_kit::page(w, "profile-full", body.child(head).child(scrolled))
}

/// The full profile over the dimmed window, while it's the one open.
pub fn overlays(w: &Window, out: &mut Vec<El>) {
    let Some(view) = w.client.state().profile.as_ref().filter(|view| view.large) else {
        return;
    };
    let look = &w.look;
    let (width, height, card) = size(w);
    let (banner, details) = profile::parts(w, view);
    let tab = shown(w, view);
    let known = mutuals_known(view);
    let mut heads = row().w_full().gap(16.0).flex_wrap();
    for entry in tabs(w.client.state(), view) {
        let label = tab_label(entry, &view.profile, known);
        let on = entry == tab;
        heads = heads.child(
            col()
                .key(format!("profile-full/tab/{entry:?}"))
                .role("button")
                .label(label.as_str())
                .focusable(true)
                .gap(4.0)
                .on_press(move |w: &mut Window| {
                    w.areas.profile.full.tab = Some(entry);
                    w.areas.profile.full.search = TextEdit::default();
                })
                .child(
                    text(label)
                        .font(if on { type_::NAME } else { type_::ROW })
                        .color(if on { look.text } else { look.muted }),
                )
                .child(el().w_full().h(2.0).fill(if on {
                    look.accent
                } else {
                    look.chat.alpha(0.0)
                })),
        );
    }
    if w.compact() {
        out.push(compact(w, banner, details, heads, page(w, view, tab)));
        return;
    }
    let side = col()
        .key("profile-full/card")
        .w(card)
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
        .radius(12.0)
        .clip_rounded(12.0)
        .child(banner)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(details),
        );
    let right = col()
        .w_full()
        .grow(1.0)
        .min_w(0.0)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_start()
                .child(heads.grow(1.0))
                .child(small_button(
                    look,
                    "profile-full/close",
                    tr("Close"),
                    Kind::Plain,
                    close,
                )),
        )
        .child(line(look))
        .child(
            col()
                .key("profile-full/page")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(page(w, view, tab)),
        );
    out.push(modal_within(
        w,
        "profile-full",
        (width, height),
        row()
            .w_full()
            .h(height)
            .padding(16.0)
            .gap(24.0)
            .radius(16.0)
            .fill(look.chat)
            .child(side)
            .child(right),
        close,
    ));
}

/// Rows the shape of what's coming, as Discord's client shows while it
/// waits: round faces for people, rounded squares for servers.
fn skeleton_rows(look: &Look, servers: bool) -> El {
    let bone = |width: f32, height: f32, radius: f32| {
        el().w(width).h(height).radius(radius).fill(look.raised)
    };
    let mut rows = col()
        .key("profile-full/loading")
        .w_full()
        .gap(12.0)
        .pt(12.0);
    for width in [180.0, 140.0, 210.0, 120.0, 170.0, 150.0] {
        rows = rows.child(
            row()
                .gap(12.0)
                .items_center()
                .child(bone(40.0, 40.0, if servers { 12.0 } else { 20.0 }))
                .child(col().gap(8.0).child(bone(width, 12.0, 6.0)).child(bone(
                    width * 0.6,
                    10.0,
                    5.0,
                ))),
        );
    }
    rows
}

/// Discord's words for an empty tab; a bot's profile words its servers as
/// the client's does.
fn empty_tab(w: &Window, view: &ProfileView, tab: Tab) -> El {
    let look = &w.look;
    let profile = &view.profile;
    let own = profile_look::own(w.client.state(), profile);
    let bot = w.client.state().relation(&profile.id) == icebreak_app_state::Relation::Bot;
    let (heading, body) = match tab {
        Tab::Activity if own => (
            tr("You don't have any activity here").to_owned(),
            tr(
                "Connect your accounts to share your in-game status and activity. You're in control of what you share.",
            ),
        ),
        Tab::Activity => (
            i18n::fill(
                tr("{} doesn't have any activity to share here"),
                &[&profile.name],
            ),
            tr(
                "Looks like this profile is still a work in progress - send them a message to say hi!",
            ),
        ),
        Tab::Friends => (
            tr("You don't have any friends in common").to_owned(),
            tr("No mutual friends yet - perfect time to make a new connection"),
        ),
        _ if bot => (String::new(), tr("No servers in common")),
        _ => (
            tr("You don't have any servers in common").to_owned(),
            tr(
                "Time to impress them with your taste...drop an invite link to your favorite server",
            ),
        ),
    };
    let mut words = col()
        .key("profile-full/empty")
        .gap(8.0)
        .items_center()
        .py(48.0);
    if !heading.is_empty() {
        words = words.child(text(heading).font(type_::TITLE).color(look.text).wrap());
    }
    words = words.child(text(body).font(type_::ROW).color(look.secondary).wrap());
    if tab == Tab::Activity
        && !own
        && w.client
            .app
            .person_choices(&profile.id)
            .contains(&icebreak_app_state::MenuChoice::Message)
    {
        let user = profile.id.clone();
        words = words.child(small_button(
            look,
            "profile-full/message",
            tr("Message"),
            Kind::Plain,
            move |w| {
                close(w);
                w.dispatch(Action::MessagePerson(user.clone()));
            },
        ));
    }
    row().w_full().center().child(words)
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

fn friends_page(w: &Window, profile: &Profile) -> El {
    let look = &w.look;
    let state = w.client.state();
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
    for friend in &profile.friends {
        if !friend_found(&search, &friend.name) {
            continue;
        }
        let presence = state
            .discord()
            .friends
            .iter()
            .find(|known| known.id == friend.id)
            .and_then(|known| known.presence)
            .filter(|presence| *presence != Presence::Offline);
        let id = friend.id.clone();
        list = list.child(list_row(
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
    list
}

fn servers_page(w: &Window, profile: &Profile) -> El {
    let look = &w.look;
    let mut list = col().w_full().gap(2.0);
    for server in &profile.servers {
        let id = server.id.clone();
        let face = w
            .icon(server.icon.as_deref(), 32.0, 10.0)
            .unwrap_or_else(|| icebreak_rune_kit::widgets::initials(look, &server.name, 32.0));
        list = list.child(list_row(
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
    list
}

fn toggle(w: &mut Window, index: usize) {
    let expanded = &mut w.areas.profile.full.expanded;
    if !expanded.remove(&index) {
        expanded.insert(index);
    }
}

fn wishlist_page(w: &Window, view: &ProfileView) -> El {
    let look = &w.look;
    let profile = &view.profile;
    let own = profile_look::own(w.client.state(), profile);
    let words = wishlist_note(profile);
    let items = match &profile.wishlist {
        Wishlist::Loaded(items) => items.as_slice(),
        _ => &[],
    };
    let mut list = col().w_full().gap(12.0);
    if !words.is_empty() {
        list = list.child(note(look, words));
    }
    if words.is_empty() && items.is_empty() {
        return list.child(note(
            look,
            if own {
                tr("Nothing on your wishlist yet.")
            } else {
                tr("Nothing on their wishlist.")
            },
        ));
    }
    wishlist_cards(w, items)
        .into_iter()
        .fold(list, |list, cards| list.child(cards))
}

/// A tab's page: rows the shape of what's coming while Discord hasn't
/// said, its words while there's nothing, else what it shows.
fn page(w: &Window, view: &ProfileView, tab: Tab) -> El {
    let look = &w.look;
    let profile = &view.profile;
    let activities = activity_cards(w, profile, false);
    let blank = match tab {
        Tab::Activity => activities.is_empty() && profile.recent.is_empty(),
        Tab::Friends => profile.friends.is_empty(),
        Tab::Servers => profile.servers.is_empty(),
        Tab::Board | Tab::Wishlist => false,
    };
    if blank {
        let known = if tab == Tab::Activity {
            !profile_look::discord(profile) || w.client.state().preview || profile.recent_came
        } else {
            mutuals_known(view)
        };
        return if known {
            empty_tab(w, view, tab)
        } else {
            skeleton_rows(look, tab == Tab::Servers)
        };
    }
    let list = col().w_full().gap(8.0).pr(14.0).pb(6.0);
    match tab {
        Tab::Activity => {
            let list = activities
                .into_iter()
                .fold(list, |list, card| list.child(card));
            recent(w, profile)
                .into_iter()
                .fold(list, |list, card| list.child(card))
        }
        Tab::Board => {
            if profile.board_asked && !profile.board_named {
                return note(look, tr("Loading the board..."));
            }
            if profile.widgets.is_empty() {
                return note(look, tr("Nothing on the board yet."));
            }
            board_cards(
                w,
                profile,
                &w.areas.profile.full.expanded,
                "profile-full",
                false,
                toggle,
            )
            .into_iter()
            .fold(list, |list, card| list.child(card))
        }
        Tab::Wishlist => wishlist_page(w, view),
        Tab::Friends => friends_page(w, profile),
        Tab::Servers => servers_page(w, profile),
    }
}
