//! Quick Switcher (`Ctrl+K`) modal driven by `AppState::switcher` and
//! `AppState::switcher_places()`.

use icebreak_app_state::{Action, AppState, Place};
use icebreak_model::chat::{ChatRoom, ChatServer};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, TextEdit, col, row, text, text_input};

use icebreak_rune_kit::chrome::modal::backdrop;
use icebreak_rune_kit::widgets::{Kind, count_pill, server_icon, typed_first};
use icebreak_rune_kit::{look::type_, window::Window};

/// What's in front of a place's name.
enum Face<'a> {
    Icon(&'static rune::Icon),
    Direct(&'a ChatRoom),
    Server(&'a ChatServer),
}

struct Entry<'a> {
    id: &'a str,
    name: &'a str,
    detail: &'a str,
    face: Face<'a>,
    mentions: u64,
}

fn collect_entries(state: &AppState) -> Vec<Entry<'_>> {
    let channel_server: std::collections::HashMap<&str, &str> = state
        .servers
        .iter()
        .flat_map(|server| {
            server
                .channels
                .iter()
                .map(move |ch| (ch.as_str(), server.name.as_str()))
        })
        .collect();
    let mut entries = Vec::new();
    let mentioned = state.switcher_mentions().into_iter().map(Place::Room);
    for place in state.switcher_places().into_iter().chain(mentioned) {
        match place {
            Place::Room(room) => {
                let server = channel_server.get(room.id.as_str()).copied();
                entries.push(Entry {
                    id: &room.id,
                    name: &room.name,
                    // A DM's face says what it is.
                    detail: if room.direct {
                        ""
                    } else {
                        server.unwrap_or(tr("Channel"))
                    },
                    face: if room.direct {
                        Face::Direct(room)
                    } else if room.voice {
                        Face::Icon(&icons::VOICE)
                    } else {
                        Face::Icon(&icons::HASH)
                    },
                    mentions: room.mentions,
                });
            }
            Place::Server(server) => entries.push(Entry {
                id: &server.id,
                name: &server.name,
                detail: tr("Server"),
                face: Face::Server(server),
                mentions: 0,
            }),
        }
    }
    entries
}

pub trait WindowSwitcher {
    fn sync_switcher(&mut self);
    fn step_switcher(&mut self, delta: isize);
    fn go_switcher(&mut self);
}

impl WindowSwitcher for Window {
    fn sync_switcher(&mut self) {
        let Some(query) = self.client.state().switcher.as_ref() else {
            if self.switcher.open {
                self.switcher.open = false;
                self.switcher.query = TextEdit::new("");
                self.switcher.told_query.clear();
                self.switcher.chosen = 0;
            }
            return;
        };
        if !self.switcher.open {
            self.switcher.open = true;
            self.switcher.query = TextEdit::new(query.clone());
            self.switcher.told_query.clone_from(query);
            self.switcher.chosen = 0;
            return;
        }
        if self.switcher.query.text != self.switcher.told_query {
            self.switcher
                .told_query
                .clone_from(&self.switcher.query.text);
            self.switcher.chosen = 0;
            let q = self.switcher.told_query.clone();
            self.dispatch(Action::SearchSwitcher(q));
        }
    }

    fn step_switcher(&mut self, delta: isize) {
        let state = self.client.state();
        let count = state.switcher_places().len() + state.switcher_mentions().len();
        if count == 0 {
            self.switcher.chosen = 0;
            return;
        }
        let next = (self.switcher.chosen as isize + delta).rem_euclid(count as isize);
        self.switcher.chosen = next as usize;
    }

    fn go_switcher(&mut self) {
        let state = self.client.state();
        let mut places = state.switcher_places();
        places.extend(state.switcher_mentions().into_iter().map(Place::Room));
        let Some(place) = places.get(self.switcher.chosen.min(places.len().saturating_sub(1)))
        else {
            return;
        };
        let id = match place {
            Place::Room(r) => r.id.clone(),
            Place::Server(s) => s.id.clone(),
        };
        self.dispatch(Action::SwitchTo(id));
    }
}

pub fn view(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let entries = collect_entries(state);
    let chosen = w.switcher.chosen.min(entries.len().saturating_sub(1));
    let searching = !w.switcher.query.text.trim().is_empty();

    let mentions_at = mentions_at(state, entries.len());
    let mut list = col().w_full().gap(2.0);
    if entries.is_empty() {
        list = list.child(
            text(if searching {
                tr("Nothing goes by that name.")
            } else {
                tr("No conversations match.")
            })
            .font(type_::ROW)
            .color(look.muted)
            .padding(10.0),
        );
    } else {
        for (index, entry) in entries.iter().enumerate() {
            if mentions_at == Some(index) {
                list = list.child(
                    text(tr("Mentions"))
                        .key("switcher/mentions")
                        .font(type_::HEADING)
                        .color(look.muted)
                        .padding(8.0),
                );
            }
            let active = index == chosen;
            let id = entry.id.to_owned();
            let mut item = row()
                .key(format!("switcher/item/{}", entry.id))
                .role("button")
                .label(entry.name)
                .focusable(true)
                .w_full()
                .h(38.0)
                .px(10.0)
                .gap(10.0)
                .items_center()
                .radius(6.0)
                .hover(look.hover)
                .on_press(move |w: &mut Window| w.dispatch(Action::SwitchTo(id.clone())))
                .child(face(w, &entry.face))
                .child(
                    text(entry.name)
                        .font(if active { type_::NAME } else { type_::ROW })
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(
                    text(entry.detail)
                        .font(type_::SMALL)
                        .color(look.muted)
                        .truncate(),
                );
            if active {
                item = item.fill(look.active);
            }
            if entry.mentions > 0 {
                item = item.child(count_pill(look, entry.mentions));
            }
            list = list.child(item);
        }
    }

    let hint = (!searching && !entries.is_empty()).then(|| {
        text(tr("Previous channels"))
            .key("switcher/previous")
            .font(type_::HEADING)
            .color(look.muted)
    });
    let modal = col()
        .key("switcher")
        .w(w.card_width(520.0))
        .max_h(520.0)
        .padding(16.0)
        .gap(10.0)
        .radius(12.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(typed_first(
                    w,
                    text_input(&w.switcher.query, type_::TITLE)
                        .key("switcher/input")
                        .label(tr("Where would you like to go?"))
                        .placeholder(tr("Where would you like to go?"), look.faint)
                        .grow(1.0)
                        .padding(12.0)
                        .fill(look.field)
                        .radius(8.0)
                        .color(look.text)
                        .on_edit(|w: &mut Window| &mut w.switcher.query)
                        .on_submit(|w: &mut Window, _| w.go_switcher()),
                ))
                // Escape and a press beside it close it on a desktop.
                .children(w.compact().then(|| {
                    icons::icon_button(
                        look,
                        "switcher/close",
                        &icons::X,
                        tr("Close"),
                        Kind::Plain,
                        close,
                    )
                })),
        )
        .children(hint)
        .child(
            col()
                .key("switcher/list")
                .w_full()
                .h(340.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
        .child(
            text(tr(
                "Start a search with @ for people, # for text channels, ! for voice channels or * for servers.",
            ))
            .font(type_::SMALL)
            .color(look.muted)
            .wrap(),
        );

    backdrop("switcher", modal.modal(true, close), close)
}

fn close(w: &mut Window) {
    w.dispatch(Action::CloseSwitcher);
}

/// The person's or server's picture, or the kind of channel.
fn face(w: &Window, face: &Face<'_>) -> El {
    let look = &w.look;
    let inner = match face {
        Face::Icon(icon) => icons::draw(icon, 20.0, look.muted),
        Face::Direct(room) => icebreak_rune_kit::places::face_at(w, room, 24.0, look.sidebar),
        Face::Server(server) => server_icon(w, server.icon.as_deref(), &server.name, 24.0),
    };
    row().size(24.0, 24.0).center().child(inner)
}

/// Where the Mentions heading goes: after the places found, when others
/// mention this account (only with nothing searched for).
fn mentions_at(state: &AppState, total: usize) -> Option<usize> {
    let mentions = state.switcher_mentions().len();
    (mentions > 0).then(|| total - mentions)
}
