//! Forward-message modal overlay driven by `AppState::forwarding`.

use icebreak_app_state::{Action, FORWARD_LIMIT, Forwarding};
use icebreak_model::network::Network;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, TextEdit, col, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, button, line};
use icebreak_rune_kit::{look::type_, window::Window};

pub fn view(w: &Window, forwarding: &Forwarding) -> El {
    let look = &w.look;
    let state = w.client.state();
    let places = state.forward_places();

    let mut list = col().w_full().gap(4.0);
    if places.is_empty() {
        list = list.child(
            text(empty_words(forwarding))
                .font(type_::ROW)
                .color(look.muted)
                .padding(8.0),
        );
    } else {
        for room in places {
            let selected = forwarding.chosen.iter().any(|id| id == &room.id);
            let id = room.id.clone();
            let prefix = if room.direct { "@" } else { "#" };
            let detail = state
                .servers
                .iter()
                .find(|s| !room.direct && s.channels.contains(&room.id))
                .map(|s| s.name.as_str())
                .unwrap_or_else(|| {
                    if room.direct {
                        tr("Direct message")
                    } else {
                        tr("Channel")
                    }
                });
            list = list.child(
                row()
                    .key(format!("forward/place/{}", room.id))
                    .role("button")
                    .label(&room.name)
                    .focusable(true)
                    .w_full()
                    .px(10.0)
                    .py(8.0)
                    .gap(8.0)
                    .items_center()
                    .radius(6.0)
                    .fill(if selected { look.active } else { look.raised })
                    .hover(look.hover)
                    .on_press(move |w: &mut Window| w.dispatch(Action::ChooseForward(id.clone())))
                    .child(if selected {
                        icons::draw(&icons::CHECK, 16.0, look.accent)
                    } else {
                        text(prefix).font(type_::NAME).color(look.muted)
                    })
                    .child(
                        text(&room.name)
                            .font(type_::ROW)
                            .color(look.text)
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(text(detail).font(type_::SMALL).color(look.muted).truncate()),
            );
        }
    }

    let send_label = match forwarding.chosen.len() {
        0 | 1 => tr("Send").to_owned(),
        count => i18n::fill(tr("Send ({})"), &[&count.min(FORWARD_LIMIT)]),
    };
    let can_send = !forwarding.chosen.is_empty() && !state.busy;

    let mut modal = col()
        .key("forward")
        .w(w.card_width(460.0))
        .max_h(600.0)
        .padding(16.0)
        .gap(10.0)
        .radius(12.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(text(tr("Forward To")).font(type_::TITLE).color(look.text))
        .child(
            text(heading_words(forwarding))
                .font(type_::SMALL)
                .color(look.secondary)
                .wrap(),
        );
    if !forwarding.quote.is_empty() {
        modal = modal.child(
            row()
                .w_full()
                .padding(8.0)
                .radius(6.0)
                .fill(look.chat)
                .child(
                    text(&forwarding.quote)
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .truncate(),
                ),
        );
    }
    let slowed: Vec<String> = forwarding
        .chosen
        .iter()
        .filter_map(|id| state.rooms.iter().find(|room| room.id == *id))
        .filter(|room| room.slowed)
        .map(|room| state.destination(room))
        .collect();
    if !w.forward_note.text.is_empty() && !slowed.is_empty() {
        modal = modal.child(
            text(slowmode_words(&slowed))
                .font(type_::SMALL)
                .color(look.secondary)
                .wrap(),
        );
    }
    if let Some(error) = &forwarding.error {
        modal = modal.child(icebreak_rune_kit::form::error(look, error));
    }
    modal = modal
        .child(
            text_input(&w.forward_search, type_::ROW)
                .key("forward/search")
                .label(tr("Search"))
                .placeholder(tr("Search"), look.faint)
                .w_full()
                .padding(8.0)
                .fill(look.field)
                .radius(6.0)
                .color(look.text)
                .on_edit(|w: &mut Window| &mut w.forward_search),
        )
        .child(
            col()
                .key("forward/list")
                .w_full()
                .h(240.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        )
        .child(line(look))
        .child(
            w.message_input(
                text_input(&w.forward_note, type_::ROW)
                    .key("forward/note")
                    .label(tr("Add an optional message..."))
                    .placeholder(tr("Add an optional message..."), look.faint)
                    .w_full()
                    .padding(8.0)
                    .fill(look.field)
                    .radius(6.0)
                    .color(look.text)
                    .on_edit(|w: &mut Window| &mut w.forward_note)
                    .on_submit(|w: &mut Window, _| send(w)),
            ),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(button(
                    look,
                    "forward/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w| w.dispatch(Action::CloseForward)),
                ))
                .child(button(
                    look,
                    "forward/send",
                    &send_label,
                    Kind::Primary,
                    can_send.then_some(send as fn(&mut Window)),
                )),
        );

    icebreak_rune_kit::motion::layer(
        col()
            .key("forward/backdrop")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(look.rail.alpha(0.75))
            .center()
            .child(icebreak_rune_kit::motion::dialog(modal)),
    )
}

fn send(w: &mut Window) {
    let note = w.forward_note.text.clone();
    w.dispatch(Action::Forward(note));
}

pub trait WindowForward {
    fn sync_forward(&mut self);
}

impl WindowForward for Window {
    fn sync_forward(&mut self) {
        let Some(fwd) = self.client.state().forwarding.as_ref() else {
            if self.forward_open {
                self.forward_open = false;
                self.forward_search = TextEdit::new("");
                self.forward_note = TextEdit::new("");
                self.told_forward_query.clear();
            }
            return;
        };
        if !self.forward_open {
            self.forward_open = true;
            self.forward_search = TextEdit::new(fwd.query.clone());
            self.told_forward_query.clone_from(&fwd.query);
            self.forward_note = TextEdit::new(fwd.note.clone());
            return;
        }
        if self.forward_search.text != self.told_forward_query {
            self.told_forward_query
                .clone_from(&self.forward_search.text);
            self.dispatch(Action::SearchForward(self.told_forward_query.clone()));
        }
    }
}

/// Under the title: what this does, or that no more places fit.
fn heading_words(forwarding: &Forwarding) -> String {
    if forwarding.chosen.len() < FORWARD_LIMIT {
        tr("Select where you want to share this message.").to_owned()
    } else {
        i18n::fill(tr("Maximum {} places at once."), &[&FORWARD_LIMIT])
    }
}

/// Where there is nowhere to forward: Discord's words for no results where
/// its places are ranked by use, or
/// that nothing matches, or that a Matrix message needs an encrypted room.
fn empty_words(forwarding: &Forwarding) -> &'static str {
    if Network::of(&forwarding.room)
        .info()
        .accounts
        .contains(icebreak_model::capability::AccountCapability::PlacesUsed)
    {
        tr("We searched far and wide. Unfortunately, no results were found.")
    } else if !forwarding.query.is_empty() {
        tr("No conversations match.")
    } else {
        tr(
            "There's nowhere to forward to yet. Icebreak forwards Matrix messages only \
             into encrypted conversations.",
        )
    }
}

/// As Discord's client warns, the message added doesn't go where slowmode
/// would hold it.
fn slowmode_words(slowed: &[String]) -> String {
    match slowed {
        [one] => i18n::fill(
            tr("The message you added will not be sent to slowmode channel: {}."),
            &[&one],
        ),
        many => i18n::fill(
            tr("The message you added will not be sent to slowmode channels: {}."),
            &[&many.join(", ")],
        ),
    }
}
