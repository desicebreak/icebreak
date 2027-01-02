//! The full profile, as large as the window lets it be: the card down its
//! left, and on the right the tabs, Board, Activity and Wishlist, over what's
//! shared, which fills the room they leave. A phone's has a tab for each
//! thing shared instead. An empty tab has Discord's words, and rows the shape
//! of what's coming while Discord hasn't said.

use crate::profile::WindowProfile;
use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, ProfileTab, ProfileView};
use icebreak_model::chat::Wishlist;
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, TextEdit, col, el, row, text};

use super::{
    profile,
    profile_shared::{friends_page, servers_page, shared_glance, shared_sections},
    profile_tabs::{activity_cards, board_cards, note, recent, wishlist_cards},
    profile_theme::Ground,
    spread::deal,
};
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    window::Window,
};
use icebreak_rune_kit::{
    profile_kit::{self, modal_within},
    profile_look,
    profile_look::{Tab, mutuals_known, tab_label, tabs, wishlist_note},
    widgets::{Kind, line, small_button},
};

/// The most the full profile takes of a very large window, and the window
/// left around it in any other.
const MOST: (f32, f32) = (1600.0, 1200.0);
const AROUND: f32 = 48.0;
/// Its padding, and the tabs over a page.
const PADDING: f32 = 16.0;
const HEADS: f32 = 45.0;
/// The least an activity's or a board's card is wide beside another.
const CARD: f32 = 300.0;

/// How large the full profile is in the window, and its card in it.
fn size(w: &Window) -> (f32, f32, f32) {
    let layout = w.mobile.layout();
    let bar = w.areas.titlebar.height.get();
    let width = (layout.width - 2.0 * AROUND).min(MOST.0).max(0.0);
    let height = (layout.height - bar - 2.0 * AROUND).min(MOST.1).max(0.0);
    // Wide enough for the lines of a code block in a bio.
    (width, height, (width * 0.38).clamp(280.0, 480.0))
}

/// How wide the card down its left is.
pub(super) fn card_width(w: &Window) -> f32 {
    size(w).2
}

/// How wide a tab's page is.
fn room(w: &Window) -> f32 {
    if w.compact() {
        w.mobile.layout().width - 24.0
    } else {
        let (width, _, card) = size(w);
        width - card - 2.0 * PADDING - 24.0 - 14.0
    }
}

/// How wide each of `columns` is.
fn column(w: &Window, columns: usize) -> f32 {
    (room(w) + 8.0) / columns as f32 - 8.0
}

/// How many columns, each `least` points wide or more, a tab's page has room
/// for: a wide window fills its width rather than list down one side of it.
pub(super) fn columns(w: &Window, least: f32, most: usize) -> usize {
    (((room(w) + 8.0) / (least + 8.0)) as usize).clamp(1, most)
}

/// The tabs on top: all of them on a phone, and elsewhere those with a page
/// of their own, since what's shared is on each page.
fn heads_of(w: &Window, view: &ProfileView) -> Vec<Tab> {
    let mut all = tabs(w.client.state(), view);
    if !w.compact() {
        all.retain(|tab| !matches!(tab, Tab::Friends | Tab::Servers));
    }
    all
}

fn shown(w: &Window, view: &ProfileView) -> Tab {
    let all = heads_of(w, view);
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

pub(super) fn close(w: &mut Window) {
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
fn compact(w: &Window, ground: &Ground, person: El, heads: El, page: El) -> El {
    let look = &w.look;
    let card = col()
        .key("profile-full/card")
        .w_full()
        .radius(12.0)
        .clip_rounded(12.0)
        .child(person);
    let card = ground.under(card);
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
    let person = profile::parts(w, view);
    let ground = Ground::of(look, &view.profile);
    let tab = shown(w, view);
    let known = mutuals_known(view);
    let mut heads = row().w_full().gap(16.0).flex_wrap();
    for entry in heads_of(w, view) {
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
        out.push(compact(w, &ground, person, heads, page(w, view, tab)));
        return;
    }
    let side = col()
        .key("profile-full/card")
        .w(card)
        .min_h(0.0)
        .radius(12.0)
        .clip_rounded(12.0)
        .child(
            col()
                .w_full()
                .h(height - 2.0 * PADDING)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(person),
        );
    let side = ground.under(side);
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
                .child(icons::ghost_button(
                    look,
                    "profile-full/close",
                    &icons::X,
                    tr("Close"),
                    (32.0, 20.0),
                    look.secondary,
                    Some(close),
                )),
        )
        .child(line(look))
        .child(
            col()
                .key("profile-full/page")
                .w_full()
                .h(height - 2.0 * PADDING - HEADS)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(wide_page(w, view, tab)),
        );
    out.push(modal_within(
        w,
        "profile-full",
        (width, height),
        row()
            .w_full()
            .padding(PADDING)
            .gap(24.0)
            .radius(16.0)
            .fill(look.chat)
            .border(1.0, look.line)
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
    list.child(wishlist_cards(w, items))
}

/// A tab's page with room to fill: what it shows, for a Board what they're
/// doing now, and what's shared. A press on the card's mutual friends or
/// servers brings those first.
fn wide_page(w: &Window, view: &ProfileView, tab: Tab) -> El {
    let mut parts = vec![page(w, view, tab)];
    if tab == Tab::Board {
        let activities = activity_cards(w, &w.look, &view.profile, false);
        if !activities.is_empty() {
            let cards = deal(activities, columns(w, CARD, 3));
            parts.push(col().w_full().pr(14.0).child(cards));
        }
    }
    let shared = shared_sections(w, view);
    let first = matches!(w.areas.profile.full.tab, Some(Tab::Friends | Tab::Servers));
    let at = if first { 0 } else { parts.len() };
    parts.splice(at..at, shared);
    col().w_full().gap(16.0).pb(6.0).children(parts)
}

/// A tab's page: rows the shape of what's coming while Discord hasn't
/// said, its words while there's nothing, else what it shows.
fn page(w: &Window, view: &ProfileView, tab: Tab) -> El {
    let look = &w.look;
    let profile = &view.profile;
    let activities = activity_cards(w, &w.look, profile, false);
    // Elsewhere the page lists all that's shared.
    let glance = if w.compact() {
        shared_glance(w, profile)
    } else {
        Vec::new()
    };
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
        return if known && tab == Tab::Activity {
            col()
                .w_full()
                .child(empty_tab(w, view, tab))
                .children(glance)
        } else if known {
            empty_tab(w, view, tab)
        } else {
            skeleton_rows(look, tab == Tab::Servers)
        };
    }
    let list = col().w_full().gap(8.0).pr(14.0).pb(6.0);
    match tab {
        Tab::Activity => {
            let across = columns(w, CARD, 3);
            let mut list = list;
            if !activities.is_empty() {
                list = list.child(deal(activities, across));
            }
            let mut lately = recent(w, &w.look, profile).into_iter();
            list = list.children(lately.next());
            list.child(deal(lately.collect(), across)).children(glance)
        }
        Tab::Board => {
            if profile.board_asked && !profile.board_named {
                return note(look, tr("Loading the board..."));
            }
            if profile.widgets.is_empty() {
                return note(look, tr("Nothing on the board yet."));
            }
            let across = columns(w, CARD, 3).min(profile.widgets.len());
            let cards = board_cards(
                w,
                profile,
                &w.areas.profile.full.expanded,
                "profile-full",
                Some(column(w, across)),
                toggle,
            );
            list.child(deal(cards, across))
        }
        Tab::Wishlist => wishlist_page(w, view),
        Tab::Friends => friends_page(w, profile),
        Tab::Servers => servers_page(w, profile),
    }
}
