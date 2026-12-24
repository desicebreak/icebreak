//! Quick Switcher (`Ctrl+K`) modal driven by `AppState::switcher` and
//! `AppState::switcher_places()`.

use icebreak_app_state::{Action, AppState, Place};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, TextEdit, col, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, button, count_pill};
use icebreak_rune_kit::{look::type_, window::Window};

struct Entry {
    id: String,
    name: String,
    detail: String,
    prefix: &'static rune::Icon,
    mentions: u64,
}

fn collect_entries(state: &AppState) -> Vec<Entry> {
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
                let prefix = if room.direct {
                    &icons::AT_SIGN
                } else if room.voice {
                    &icons::VOICE
                } else {
                    &icons::HASH
                };
                let detail = (!room.direct)
                    .then(|| channel_server.get(room.id.as_str()).copied())
                    .flatten()
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        if room.direct {
                            tr("Direct message").to_owned()
                        } else {
                            tr("Channel").to_owned()
                        }
                    });
                entries.push(Entry {
                    id: room.id.clone(),
                    name: room.name.clone(),
                    detail,
                    prefix,
                    mentions: room.mentions,
                });
            }
            Place::Server(server) => {
                entries.push(Entry {
                    id: server.id.clone(),
                    name: server.name.clone(),
                    detail: tr("Server").to_owned(),
                    prefix: &icons::COMMUNITY,
                    mentions: 0,
                });
            }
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
    let mut list = col().w_full().gap(4.0);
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
                    text(tr("MENTIONS"))
                        .key("switcher/mentions")
                        .font(type_::HEADING)
                        .color(look.muted)
                        .padding(8.0),
                );
            }
            let active = index == chosen;
            let id = entry.id.clone();
            let mut item = row()
                .key(format!("switcher/item/{}", entry.id))
                .role("button")
                .label(&entry.name)
                .focusable(true)
                .w_full()
                .h(38.0)
                .px(10.0)
                .gap(8.0)
                .items_center()
                .radius(6.0)
                .fill(if active { look.active } else { look.raised })
                .hover(look.hover)
                .on_press(move |w: &mut Window| w.dispatch(Action::SwitchTo(id.clone())))
                .child(icons::draw(entry.prefix, 18.0, look.muted))
                .child(
                    text(&entry.name)
                        .font(if active { type_::NAME } else { type_::ROW })
                        .color(look.text)
                        .grow(1.0)
                        .truncate(),
                )
                .child(
                    text(&entry.detail)
                        .font(type_::SMALL)
                        .color(look.muted)
                        .truncate(),
                );
            if entry.mentions > 0 {
                item = item.child(count_pill(look, entry.mentions));
            }
            list = list.child(item);
        }
    }

    let hint = (!searching && !entries.is_empty()).then(|| {
        text(tr("PREVIOUS CHANNELS"))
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
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(
                    text_input(&w.switcher.query, type_::TITLE)
                        .key("switcher/input")
                        .label(tr("Where would you like to go?"))
                        .placeholder(tr("Where would you like to go?"), look.faint)
                        .grow(1.0)
                        .padding(10.0)
                        .fill(look.field)
                        .radius(8.0)
                        .color(look.text)
                        .on_edit(|w: &mut Window| &mut w.switcher.query)
                        .on_submit(|w: &mut Window, _| w.go_switcher()),
                )
                .child(button(
                    look,
                    "switcher/close",
                    tr("Close"),
                    Kind::Plain,
                    Some(|w| w.dispatch(Action::CloseSwitcher)),
                )),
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

    col()
        .key("switcher/backdrop")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(look.rail.alpha(0.75))
        .center()
        .child(modal)
}

/// Where the Mentions heading goes: after the places found, when others
/// mention this account (only with nothing searched for).
fn mentions_at(state: &AppState, total: usize) -> Option<usize> {
    let mentions = state.switcher_mentions().len();
    (mentions > 0).then(|| total - mentions)
}
