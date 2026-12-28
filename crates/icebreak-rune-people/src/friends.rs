//! The Friends and Message Requests screens on the DM home, in place of a
//! conversation. Visible rows load their avatars on demand.

use crate::menu::person::WindowMenuPerson;
use std::rc::Rc;

use icebreak_app_state::{Action, AppState, DmScreen, SettingsAction};
mod header;
use icebreak_model::chat::{Blocked, Friend, Presence};
use icebreak_protocol::chat::RelationshipChange;
use icebreak_text::i18n::tr;
use rune::{El, GrowthSpec, ScrollSpec, TextStyle, col, el, row, text, text_input};

pub use icebreak_rune_kit::ui::friends::FriendTab;
use icebreak_rune_kit::widgets::{Kind, avatar, line, small_button};
use icebreak_rune_kit::{
    fonts, icons,
    look::{Look, type_},
    window::Window,
};

pub(crate) const ROW: f32 = 62.0;
/// The least a friend's row is wide with others beside it, the gap between
/// them, and the most that share a line.
const COLUMN: f32 = 600.0;
const COLUMN_GAP: f32 = 24.0;
const COLUMNS: usize = 3;
const HEADING: TextStyle = TextStyle::new(13.0, 600.0);
pub(crate) const STATUS: TextStyle = TextStyle::new(13.0, 500.0);

pub fn view(w: &Window, screen: DmScreen) -> El {
    match screen {
        DmScreen::Friends => {
            let (header, menu) = (header::view(w), header::menu(w));
            let content = if let Some(dialog) = &w.client.state().add_friend {
                super::friends_extra::add_friend_view(w, dialog)
            } else if w.friends.tab == FriendTab::Pending {
                beside(w, super::pending::view(w))
            } else {
                beside(w, friends_list(w))
            };
            screen_of(w, "friends", header, content).children(menu)
        }
        DmScreen::Requests => {
            let content = beside(w, super::requests::view(w));
            screen_of(w, "requests/page", super::requests::header(w), content)
        }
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

/// The window's width without the inbox, which takes its room from the page.
pub(crate) fn page_window(w: &Window) -> f32 {
    let inbox = w.inbox_ui.open && !w.compact();
    w.mobile.layout().width - if inbox { w.side(360.0) } else { 0.0 }
}

/// A list with Active Now beside it, where there's room.
fn beside(w: &Window, main: El) -> El {
    crate::chrome::active_now::beside(w, main, page_window(w))
}

/// A screen in place of a conversation: its header over its content.
fn screen_of(w: &Window, key: &str, header: El, content: El) -> El {
    let look = &w.look;
    col()
        .key(key)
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

pub(crate) fn contains_lower(haystack: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle_lower.is_ascii() {
        let needle = needle_lower.as_bytes();
        return haystack
            .as_bytes()
            .windows(needle.len())
            .any(|w| w.eq_ignore_ascii_case(needle));
    }
    haystack.char_indices().any(|(start, _)| {
        let mut hay_chars = haystack[start..].chars().flat_map(char::to_lowercase);
        needle_lower.chars().all(|nc| hay_chars.next() == Some(nc))
    })
}

fn matching_friends(state: &AppState, tab: FriendTab, query: &str) -> Rc<[usize]> {
    let trimmed = query.trim();
    let needle = (!trimmed.is_empty()).then(|| trimmed.to_lowercase());
    state
        .discord()
        .friends
        .iter()
        .enumerate()
        .filter(|(_, friend)| {
            let online_ok = tab != FriendTab::Online
                || !matches!(friend.presence, None | Some(Presence::Offline));
            let query_ok = needle
                .as_deref()
                .is_none_or(|n| contains_lower(&friend.name, n));
            online_ok && query_ok
        })
        .map(|(i, _)| i)
        .collect()
}

fn matching_blocked(state: &AppState, query: &str) -> Rc<[usize]> {
    let trimmed = query.trim();
    let needle = (!trimmed.is_empty()).then(|| trimmed.to_lowercase());
    state
        .discord()
        .blocked
        .iter()
        .enumerate()
        .filter(|(_, person)| {
            needle.as_deref().is_none_or(|n| {
                contains_lower(&person.name, n)
                    || person
                        .username
                        .as_deref()
                        .is_some_and(|u| contains_lower(u, n))
            })
        })
        .map(|(i, _)| i)
        .collect()
}

/// The search field over the page's rows.
pub(crate) fn search(w: &Window) -> El {
    let look = &w.look;
    row().w_full().pl(24.).pr(16.).pt(12.).child(
        row()
            .key("friends/search-box")
            .w_full()
            .h(40.)
            .items_center()
            .gap(11.)
            .px(12.)
            .border(1., look.line)
            .radius(8.)
            .child(icons::draw(&icons::SEARCH, 16., look.secondary))
            .child(
                text_input(&w.friends.filter, type_::ROW)
                    .key("friends/search")
                    .label(tr("Search"))
                    .placeholder(tr("Search"), look.faint)
                    .grow(1.)
                    .min_w(0.)
                    .h(38.)
                    .align_y(rune::Align::Center)
                    .color(look.text)
                    .on_edit(|w: &mut Window| &mut w.friends.filter),
            ),
    )
}

/// "Online – 73", over the rows it counts.
pub(crate) fn count_heading(look: &Look, label: &str, count: usize) -> El {
    row()
        .w_full()
        .px(24.)
        .pt(6.)
        .h(58.)
        .items_center()
        .child(count_text(look, label, count))
}

pub(crate) fn count_text(look: &Look, label: &str, count: usize) -> El {
    text(format!("{label} \u{2013} {count}"))
        .font(HEADING)
        .color(look.text)
}

#[derive(Clone, Copy)]
struct FriendFlags {
    decorations: bool,
    name_styles: bool,
    server_tags: bool,
}

impl FriendFlags {
    fn read(w: &Window) -> Self {
        Self {
            decorations: w.prefs.decorations(),
            name_styles: w.prefs.name_styles(),
            server_tags: w.prefs.server_tags(),
        }
    }
}

fn friends_list(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let query = &w.friends.filter.text;
    let columns = columns(page_window(w));
    let (heading, body) = if w.friends.tab == FriendTab::Blocked {
        let list = matching_blocked(state, query);
        let count = list.len();
        let heading = count_heading(look, tr("Blocked"), count);
        let body = if count == 0 {
            super::friends_extra::no_blocked(w, !query.trim().is_empty())
        } else {
            roster(
                columns,
                state.discord().blocked.clone(),
                list,
                |p| format!("blocked/{}", p.id),
                |_, p| [p.avatar.as_deref(), None, None],
                blocked_row,
            )
        };
        (heading, body)
    } else {
        let list = matching_friends(state, w.friends.tab, query);
        let count = list.len();
        let label = match w.friends.tab {
            FriendTab::Online => tr("Online"),
            _ => tr("All Friends"),
        };
        let opening = count == 0 && state.discord_opening();
        let heading = if opening {
            el()
        } else {
            count_heading(look, label, count)
        };
        let body = if opening {
            icebreak_rune_kit::widgets::rows_to_come(look, 8, 32.0, ROW)
        } else if count == 0 && state.discord().friends.is_empty() {
            super::friends_extra::no_friends(w)
        } else if count == 0 {
            let empty = if !query.trim().is_empty() {
                tr("No friend's name matches that.")
            } else {
                tr("None of your friends are around right now.")
            };
            text(empty).font(type_::ROW).color(look.muted).padding(16.0)
        } else {
            let flags = FriendFlags::read(w);
            roster(
                columns,
                state.discord().friends.clone(),
                list,
                |p| format!("friend/{}", p.id),
                |flags, p| {
                    [
                        p.avatar.as_deref(),
                        p.decoration.as_deref().filter(|_| flags.decorations),
                        p.tag
                            .as_ref()
                            .filter(|_| flags.server_tags)
                            .and_then(|tag| tag.badge.as_deref()),
                    ]
                },
                move |w, p| friend_row(w, p, flags),
            )
        };
        (heading, body)
    };
    let note = (w.friends.tab != FriendTab::Blocked)
        .then(|| super::friends_extra::blocked_note(w))
        .flatten()
        .map(|note| row().w_full().pl(24.0).pr(16.0).pt(12.0).child(note));
    let mut page = col().grow(1.0).min_h(0.0).min_w(0.0);
    if let Some(note) = note {
        page = page.child(note);
    }
    page.child(search(w)).child(heading).child(
        col()
            .key("friends/scroll")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .pl(14.)
            .pr(26.)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(body),
    )
}

/// How many friends share a line in a window this wide: a row across an
/// ultrawide's page has its buttons far from its name.
fn columns(window_width: f32) -> usize {
    // The rail and the sidebar, then the list's own margins.
    let list = window_width - 376.0 - crate::chrome::active_now::width(window_width) - 40.0;
    (((list + COLUMN_GAP) / (COLUMN + COLUMN_GAP)) as usize).clamp(1, COLUMNS)
}

/// Keep the same account snapshot and matching indices for key lookup,
/// visible rows and avatar requests, even if a sync replaces the roster.
fn roster<T: 'static>(
    columns: usize,
    people: std::sync::Arc<[T]>,
    indices: Rc<[usize]>,
    key: fn(&T) -> String,
    pictures: impl Fn(FriendFlags, &T) -> [Option<&str>; 3] + 'static,
    draw: impl Fn(&Window, &T) -> El + 'static,
) -> El {
    let keyed = people.clone();
    let visible = people.clone();
    let keys = indices.clone();
    let rows = indices.clone();
    col()
        .key("friends/rows")
        .w_full()
        .growth(GrowthSpec::default())
        .scroll_anchor_off_top()
        .virtual_rows(
            indices.len().div_ceil(columns),
            ROW,
            move |_: &Window, i| key(&keyed[keys[i * columns]]).into(),
            move |w: &Window, i| {
                if columns == 1 {
                    return draw(w, &people[rows[i]]);
                }
                let first = i * columns;
                row()
                    .w_full()
                    .gap(COLUMN_GAP)
                    .children((first..first + columns).map(|at| {
                        let cell = el().w(0.0).grow(1.0);
                        match rows.get(at) {
                            Some(&person) => cell.child(draw(w, &people[person])),
                            None => cell,
                        }
                    }))
            },
        )
        .on_visible_rows(move |w: &mut Window, range| {
            if !w.client.state().preview && !range.is_empty() {
                let flags = FriendFlags::read(w);
                let urls = w.missing(
                    indices
                        .get(range.start * columns..(range.end * columns).min(indices.len()))
                        .unwrap_or_default()
                        .iter()
                        .flat_map(|&i| pictures(flags, &visible[i]))
                        .flatten(),
                );
                w.load(urls);
            }
            false
        })
}

fn presence_words(presence: Option<Presence>) -> &'static str {
    match presence {
        Some(Presence::DoNotDisturb) => tr("Do Not Disturb"),
        Some(Presence::Idle) => tr("Idle"),
        Some(Presence::Online | Presence::Mobile) => tr("Online"),
        _ => tr("Offline"),
    }
}

fn friend_row(w: &Window, friend: &Friend, flags: FriendFlags) -> El {
    let look = &w.look;
    let mut face = avatar(
        w,
        friend.avatar.as_deref(),
        &friend.name,
        32.,
        None,
        look.chat,
    );
    if flags.decorations
        && let Some(art) = w.icon(friend.decoration.as_deref(), 40., 0.)
    {
        face = el().size(32., 32.).child(face).child(
            art.key(format!("friend-decoration/{}", friend.id))
                .absolute(-4., -4.),
        );
    }
    let face =
        icebreak_rune_kit::widgets::with_presence(face, look, 32., friend.presence, look.chat);
    let style = friend.style.as_ref().filter(|_| flags.name_styles);
    let font = style.map_or(11, |style| style.font);
    let mut name = fonts::name_text(font, &friend.name, type_::NAME)
        .color(look.text)
        .truncate()
        .shrink()
        .min_w(0.);
    if let Some(style) = style {
        name = look.styled(name, style.colors(), look.chat);
    }
    let mut title = row().w_full().items_center().gap(6.).child(name);
    if let Some(tag) = friend.tag.as_ref().filter(|_| flags.server_tags) {
        title = title
            .child(crate::members::art::tag_chip(w, tag).key(format!("friend-tag/{}", friend.id)));
    }
    let status = friend
        .activity
        .as_deref()
        .unwrap_or_else(|| presence_words(friend.presence));
    let dm_id: Rc<str> = friend.id.as_str().into();
    let msg_id = dm_id.clone();
    let menu_id = dm_id.clone();
    let right_click_id = dm_id.clone();
    row()
        .role("button")
        .label(&friend.name)
        .focusable(true)
        .w_full()
        .h(ROW)
        .px(10.0)
        .pt(2.0)
        .gap(10.0)
        .items_center()
        .radius(8.0)
        .hover(look.hover)
        .on_secondary_press(move |w: &mut Window, at, tx| {
            w.felt(tx);
            w.open_person_menu(&right_click_id, (at.x, at.y), "Friends");
        })
        .on_press(move |w: &mut Window| w.dispatch(Action::MessagePerson(dm_id.to_string())))
        .child(
            el().pin(Some(10.), Some(0.), Some(10.), None)
                .h(1.)
                .fill(look.line),
        )
        .child(face.mr(2.))
        .child(col().grow(1.).shrink().min_w(0.).child(title).child(
            icebreak_rune_kit::status_text::sized(w, status, look.secondary, STATUS),
        ))
        .child(
            icons::ghost_button(
                look,
                format!("friend-msg/{}", friend.id),
                &icons::MESSAGE_CIRCLE,
                tr("Message"),
                (36., 20.),
                look.secondary,
                Some(move |w: &mut Window| w.dispatch(Action::MessagePerson(msg_id.to_string()))),
            )
            .radius(18.),
        )
        .child(
            row()
                .key(format!("friend-more/{}", friend.id))
                .role("button")
                .label(tr("More"))
                .help(tr("More"))
                .focusable(true)
                .size(36., 36.)
                .radius(18.)
                .center()
                .hover(look.active)
                .child(icons::draw(&icons::ELLIPSIS_VERTICAL, 20., look.secondary))
                .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
                    let at = crate::menu::person::pressed_at(w, tx);
                    w.open_person_menu(&menu_id, at, "Friends");
                    if w.areas.menus.menu.is_none() {
                        w.dispatch(Action::ShowFriendProfile {
                            user: menu_id.to_string(),
                            large: false,
                        });
                    }
                }),
        )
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
                w.dispatch(Action::Settings(SettingsAction::ChangeRelationship {
                    user: id.clone(),
                    change: RelationshipChange::Unblock,
                    location: "Friends",
                }));
            },
        ))
}
