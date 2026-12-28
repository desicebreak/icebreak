//! The inbox's Unreads tab, as Discord's lists it: each room with something
//! waiting, in Discord's order, with its place, bell, Mark As Read and fold,
//! and "You're all caught up!" when nothing is.

use crate::inbox::WindowInbox;
use icebreak_app_account::prelude::*;
use icebreak_app_state::Action;
use icebreak_model::chat::{ChatRoom, ChatServer, NotifyLevel};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{self, tr};
use rune::{El, col, el, row, text};

use icebreak_rune_kit::chrome::modal;
use icebreak_rune_kit::{
    found,
    look::{Look, type_},
    widgets::{Kind, count_pill, small_button},
    window::Window,
};

/// How many rooms' messages are asked for as the tab opens.
const ASK: usize = 20;
/// Messages shown under a room's header.
const SHOWN: usize = 4;

/// Where a room sorts, as Discord's tab does.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Order {
    Direct,
    Mentioned,
    AllMessages,
    Default,
    NoNotifications,
}

pub struct Block<'a> {
    pub room: &'a ChatRoom,
    server: Option<&'a ChatServer>,
    order: Order,
}

/// Whether a room is one the tab lists.
fn listed(room: &ChatRoom) -> bool {
    if room.request || room.unlisted || room.locked || room.muted || !room.has_text() {
        return false;
    }
    if room.direct {
        room.mentions > 0
    } else {
        room.unread > 0 || room.mentions > 0
    }
}

/// The rooms with something waiting: a muted one never, a DM only with a
/// mention.
pub fn blocks(w: &Window) -> Vec<Block<'_>> {
    let state = w.client.state();
    let mut channel_server: Option<std::collections::HashMap<&str, &ChatServer>> = None;
    let mut blocks: Vec<Block<'_>> = state
        .rooms
        .iter()
        .filter(|room| listed(room))
        .filter(|room| {
            w.areas
                .chrome
                .read
                .get(&room.id)
                .is_none_or(|at| *at != room.last_read)
        })
        .filter_map(|room| {
            let server = if room.direct {
                None
            } else {
                let map = channel_server.get_or_insert_with(|| {
                    let mut map = std::collections::HashMap::new();
                    for server in &state.servers {
                        let server = server.as_ref();
                        for channel in &server.channels {
                            map.entry(channel.as_str()).or_insert(server);
                        }
                    }
                    map
                });
                map.get(room.id.as_str()).copied()
            };
            if server.is_some_and(|server| server.muted) {
                return None;
            }
            let order = if room.direct {
                Order::Direct
            } else if room.mentions > 0 {
                Order::Mentioned
            } else {
                match w
                    .client
                    .app
                    .notifications(&room.id)
                    .map(|notify| notify.level.unwrap_or(notify.inherited))
                {
                    Some(NotifyLevel::All) => Order::AllMessages,
                    Some(NotifyLevel::Nothing) => Order::NoNotifications,
                    _ => Order::Default,
                }
            };
            Some(Block {
                room: room.as_ref(),
                server,
                order,
            })
        })
        .collect();
    blocks.sort_by_key(|block| block.order);
    blocks
}

/// The rooms whose messages the tab asks for as it opens.
pub fn first_ids(w: &Window) -> Vec<String> {
    blocks(w)
        .iter()
        .filter(|block| !block.room.forum)
        .take(ASK)
        .map(|block| block.room.id.clone())
        .collect()
}

/// Where a room is: its server and category, or a group's size.
fn place(block: &Block<'_>) -> String {
    let room = block.room;
    match block.server {
        Some(server) if room.category.is_empty() => server.name.clone(),
        Some(server) => format!("{} \u{203A} {}", server.name, room.category),
        None if room.direct && room.person.is_none() => {
            i18n::trn("{n} Member", "{n} Members", room.members.max(1) as usize)
        }
        None => String::new(),
    }
}

/// What the tab says with nothing waiting, and its tip about the keys.
fn caught_up(w: &Window) -> El {
    let look = &w.look;
    let tip = if cfg!(target_os = "macos") {
        tr("Open the Inbox by pressing CMD+I, and mark your top message as read with CMD+Shift+E.")
    } else {
        tr(
            "Open the Inbox by pressing CTRL+I, and mark your top message as read with CTRL+Shift+E.",
        )
    };
    let said = col()
        .key("inbox/caught-up")
        .w_full()
        .items_center()
        .gap(12.0)
        .padding(24.0)
        .child(rune::icon(&icons::INBOX, 32.0).color(look.secondary))
        .child(
            text(tr("You're all caught up!"))
                .font(type_::TITLE)
                .color(look.text),
        );
    // A phone has no keys to tell of.
    if w.fingers() {
        return said;
    }
    said.child(
        row()
            .gap(4.0)
            .flex_wrap()
            .child(text(tr("Protip: ")).font(type_::HEADING).color(look.accent))
            .child(text(tip).font(type_::SMALL).color(look.secondary).wrap()),
    )
}

fn divider(w: &Window, words: &str) -> El {
    let look = &w.look;
    row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(el().grow(1.0).h(1.0).fill(look.line))
        .child(
            text(words.to_owned())
                .font(type_::HEADING)
                .color(look.muted),
        )
        .child(el().grow(1.0).h(1.0).fill(look.line))
}

/// A small icon button of a room's header.
fn tool(w: &Window, key: String, label: &str, icon: &'static rune::Icon) -> El {
    let look = &w.look;
    row()
        .key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .size(28.0, 28.0)
        .center()
        .radius(6.0)
        .hover(look.hover)
        .child(icons::draw(icon, 18.0, look.secondary))
}

fn header(w: &Window, block: &Block<'_>, folded: bool) -> El {
    let look = &w.look;
    let room = block.room;
    let open = room.id.clone();
    let mut name = row().gap(6.0).items_center().child(
        text(if room.direct {
            room.name.clone()
        } else {
            format!("#{}", room.name)
        })
        .font(type_::HEADING)
        .color(look.text)
        .truncate(),
    );
    if room.mentions > 0 {
        name = name.child(count_pill(look, room.mentions));
    }
    let mut words = col().gap(2.0).child(name);
    let place = place(block);
    if !place.is_empty() {
        words = words.child(
            text(place)
                .font(type_::SMALL)
                .color(look.secondary)
                .truncate(),
        );
    }
    let mut buttons = row().gap(2.0).items_center();
    if !room.direct {
        let bell = room.id.clone();
        buttons = buttons.child(
            tool(
                w,
                format!("inbox/bell/{}", room.id),
                tr("Notification Settings"),
                &icons::BELL,
            )
            .on_press(move |w: &mut Window| w.areas.chrome.bell = Some(bell.clone())),
        );
    }
    let read = room.id.clone();
    let fold = room.id.clone();
    buttons = buttons
        .child(
            tool(
                w,
                format!("inbox/mark-read/{}", room.id),
                tr("Mark As Read"),
                &icons::CHECK_DOUBLE,
            )
            .on_press(move |w: &mut Window| mark_read(w, &read)),
        )
        .child(
            tool(
                w,
                format!("inbox/fold/{}", room.id),
                if folded { tr("Expand") } else { tr("Collapse") },
                if folded {
                    &icons::CHEVRON_RIGHT
                } else {
                    &icons::CHEVRON_DOWN
                },
            )
            .on_press(move |w: &mut Window| {
                let folds = &mut w.areas.chrome.folded;
                if !folds.remove(&fold) {
                    folds.insert(fold.clone());
                }
            }),
        );
    row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            row()
                .key(format!("inbox/open/{}", room.id))
                .role("button")
                .label(&room.name)
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .child(words)
                .on_press(move |w: &mut Window| {
                    w.close_inbox();
                    w.dispatch(Action::SelectRoom(open.clone()));
                }),
        )
        .child(buttons)
}

/// A message's shape while a room's are fetched, its words `width` long.
fn bones(look: &Look, width: f32) -> El {
    let bone = |width: f32, height: f32, radius: f32| {
        el().w(width).h(height).radius(radius).fill(look.raised)
    };
    row()
        .w_full()
        .padding(6.0)
        .gap(10.0)
        .child(bone(32.0, 32.0, 16.0))
        .child(
            col()
                .gap(8.0)
                .pt(3.0)
                .child(bone(90.0, 10.0, 5.0))
                .child(bone(width, 10.0, 5.0)),
        )
}

/// A room's unread messages, or why they didn't come.
fn messages(w: &Window, room: &ChatRoom) -> El {
    let look = &w.look;
    let state = w.client.state();
    let mut out = col().w_full().gap(4.0);
    match state.unreads.get(&room.id) {
        Some(Some(Ok(page))) => {
            for msg in page.messages.iter().take(SHOWN) {
                let room_id = room.id.clone();
                let item = msg.item.clone();
                out = out.child(
                    col()
                        .key(format!("inbox/msg/{}/{}", room.id, msg.item))
                        .role("button")
                        .label(&msg.author)
                        .focusable(true)
                        .w_full()
                        .padding(6.0)
                        .gap(2.0)
                        .radius(6.0)
                        .hover(look.hover)
                        .child(found::message(
                            w,
                            format!("inbox/msg/{}/{}/body", room.id, msg.item),
                            &room.id,
                            msg,
                            None,
                        ))
                        .on_press(move |w: &mut Window| {
                            w.dispatch(Action::JumpInRoom {
                                room: room_id.clone(),
                                item: item.clone(),
                            });
                        }),
                );
            }
            if page.more
                && let Some(last) = page.messages.last()
            {
                let room_id = room.id.clone();
                let item = last.item.clone();
                out = out.child(small_button(
                    look,
                    format!("inbox/all/{}", room.id),
                    tr("View all unreads \u{203A}"),
                    Kind::Plain,
                    move |w| {
                        w.close_inbox();
                        w.dispatch(Action::JumpInRoom {
                            room: room_id.clone(),
                            item: item.clone(),
                        });
                    },
                ));
            }
            out
        }
        Some(Some(Err(err))) => out.child(icebreak_rune_kit::form::error(look, err)),
        _ => out.children([150.0, 210.0].map(|width| bones(look, width))),
    }
}

/// The Unreads tab's body.
pub fn body(w: &Window) -> El {
    let look = &w.look;
    let blocks = blocks(w);
    if blocks.is_empty() {
        return caught_up(w);
    }
    let state = w.client.state();
    let mut list = col().w_full().gap(10.0);
    let mut divided = false;
    for block in &blocks {
        if block.order == Order::NoNotifications && !divided {
            divided = true;
            list = list.child(divider(w, tr("Notifications disabled")));
        }
        let room = block.room;
        let folded = w.areas.chrome.folded.contains(&room.id);
        let mut card = col()
            .key(format!("inbox/unread/{}", room.id))
            .w_full()
            .padding(10.0)
            .gap(6.0)
            .radius(8.0)
            .fill(look.chat)
            .child(header(w, block, folded));
        if !folded && !room.forum {
            card = card.child(messages(w, room));
            // The first few are asked for as the tab opens, the rest as the
            // list scrolls to them.
            if !state.unreads.contains_key(&room.id) {
                let id = room.id.clone();
                card = card.on_visible(move |w: &mut Window, shows, _| {
                    if shows {
                        w.dispatch(Action::LoadUnreads(vec![id.clone()]));
                    }
                });
            }
        }
        list = list.child(card);
    }
    list
}

/// Marks a room read, and keeps it out of the tab at once.
fn mark_read(w: &mut Window, room: &str) {
    let last = w
        .client
        .state()
        .rooms
        .iter()
        .find(|listed| listed.id == room)
        .map(|listed| listed.last_read.clone());
    w.dispatch(Action::MarkRead(room.to_owned()));
    if let Some(last) = last {
        w.areas.chrome.read.insert(room.to_owned(), last);
    }
}

/// Marks every room the tab lists read, as Discord's Mark All as Read.
fn mark_all(w: &mut Window) {
    let rooms: Vec<String> = blocks(w).iter().map(|b| b.room.id.clone()).collect();
    for room in rooms {
        mark_read(w, &room);
    }
    w.areas.chrome.confirm_all = false;
}

/// Mark all as read's question over the window.
pub fn confirm_all(w: &Window) -> El {
    let panel = modal::panel(
        w,
        "inbox/confirm-all",
        tr("Mark all as read?"),
        vec![modal::words(
            w,
            tr(
                "This will mark all your unmuted channels as read. Are you sure you want to continue?",
            ),
        )],
        modal::choice(
            w,
            "inbox/confirm-all",
            |w| w.areas.chrome.confirm_all = false,
            tr("Mark As Read"),
            Kind::Primary,
            mark_all,
        ),
    );
    modal::backdrop("inbox/confirm-all", panel, |w| {
        w.areas.chrome.confirm_all = false;
    })
}

/// What the Mentions tab says with nothing to list.
pub fn made_it_through(w: &Window) -> El {
    let look = &w.look;
    col()
        .key("inbox/mentions-empty")
        .w_full()
        .items_center()
        .gap(8.0)
        .padding(16.0)
        .child(
            text(tr("You made it through everything!"))
                .font(type_::TITLE)
                .color(look.text),
        )
        .child(
            text(tr(
                "Whenever someone mentions you it will be saved here for 7 days.",
            ))
            .font(type_::ROW)
            .color(look.muted)
            .wrap(),
        )
}

/// Rooms with mentions but no message kept, as rows under the pings.
pub fn more_with_mentions(w: &Window) -> Vec<El> {
    let look = &w.look;
    let state = w.client.state();
    state
        .rooms
        .iter()
        .filter(|room| !room.request && !room.unlisted && room.mentions > 0)
        .filter(|room| !state.recent_mentions.iter().any(|(id, _)| *id == room.id))
        .map(|room| {
            let id = room.id.clone();
            row()
                .key(format!("inbox/more/{}", room.id))
                .role("button")
                .label(&room.name)
                .focusable(true)
                .w_full()
                .padding(10.0)
                .gap(8.0)
                .items_center()
                .radius(8.0)
                .fill(look.chat)
                .hover(look.hover)
                .child(
                    text(if room.direct {
                        room.name.clone()
                    } else {
                        format!("#{}", room.name)
                    })
                    .font(type_::ROW)
                    .color(look.text)
                    .grow(1.0)
                    .truncate(),
                )
                .child(count_pill(look, room.mentions))
                .on_press(move |w: &mut Window| {
                    w.close_inbox();
                    w.dispatch(Action::SelectRoom(id.clone()));
                })
        })
        .collect()
}

pub trait WindowChromeUnreads {
    /// Ctrl+Shift+E, as Discord's: the Unreads tab's top room that isn't
    /// folded is marked read, while the tab shows.
    fn mark_top_unread(&mut self);
}

impl WindowChromeUnreads for Window {
    fn mark_top_unread(&mut self) {
        if !self.inbox_ui.open || self.inbox_ui.tab != crate::inbox::InboxTab::Unreads {
            return;
        }
        let top = blocks(self)
            .iter()
            .find(|block| !self.areas.chrome.folded.contains(&block.room.id))
            .map(|block| block.room.id.clone());
        if let Some(room) = top {
            mark_read(self, &room);
        }
    }
}
