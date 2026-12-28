//! Forward To: choose up to five conversations (a search finds them, those
//! chosen tick), add a message if you like, and send. Driven by
//! `AppState::forwarding`.

use icebreak_app_state::{Action, FORWARD_LIMIT, Forwarding};
use icebreak_model::{chat::ChatRoom, network::Network};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, TextEdit, col, el, row, text, text_input};

use icebreak_rune_kit::chrome::modal::backdrop;
use icebreak_rune_kit::widgets::{Kind, button, fitting_body, modal_card_fitting, typed_first};
use icebreak_rune_kit::{icons, look::type_, places, window::Window};

pub fn view(w: &Window, forwarding: &Forwarding) -> El {
    let look = &w.look;
    let state = w.client.state();
    let rooms = state.forward_places();

    let mut list = col().w_full().gap(2.0);
    if rooms.is_empty() {
        list = list.child(
            text(empty_words(forwarding))
                .font(type_::ROW)
                .color(look.muted)
                .padding(8.0)
                .wrap(),
        );
    }
    for room in rooms {
        list = list.child(place(w, forwarding, room));
    }

    let head = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(tr("Forward To")).font(type_::TITLE).color(look.text))
                .child(
                    text(heading_words(forwarding))
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .wrap(),
                ),
        )
        .child(w.tapped(icons::icon_button(
            look,
            "forward/cancel",
            &icons::X,
            tr("Close"),
            Kind::Plain,
            close,
        )));
    let search = text_input(&w.forward_search, type_::ROW)
        .key("forward/search")
        .label(tr("Search"))
        .placeholder(tr("Search"), look.faint)
        .align_y(Align::Center)
        .w_full()
        .h(40.0)
        .px(12.0)
        .fill(look.field)
        .radius(8.0)
        .color(look.text)
        .on_edit(|w: &mut Window| &mut w.forward_search);
    let mut modal = modal_card_fitting(w, "forward", 480.0, 640.0)
        .gap(12.0)
        .child(head)
        .child(typed_first(w, search))
        // A few places take only the room they need, down to a height that
        // keeps the search from shrinking the card to nothing.
        .child(
            fitting_body(w, list, LIST)
                .key("forward/list")
                .min_h(if w.compact() { 0.0 } else { LIST_LEAST }),
        );
    if !forwarding.quote.is_empty() {
        modal = modal.child(
            row()
                .w_full()
                .gap(10.0)
                .items_center()
                .child(el().size(3.0, 20.0).radius(1.5).fill(look.spine))
                .child(
                    text(&forwarding.quote)
                        .font(type_::ROW)
                        .color(look.secondary)
                        .grow(1.0)
                        .min_w(0.0)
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
    let send_label = match forwarding.chosen.len() {
        0 | 1 => tr("Send").to_owned(),
        count => i18n::fill(tr("Send ({})"), &[&count.min(FORWARD_LIMIT)]),
    };
    let can_send = !forwarding.chosen.is_empty() && !state.busy;
    let note = text_input(&w.forward_note, type_::ROW)
        .key("forward/note")
        .label(tr("Add an optional message..."))
        .placeholder(tr("Add an optional message..."), look.faint)
        .align_y(Align::Center)
        .grow(1.0)
        .min_w(0.0)
        .h(w.tap(40.0))
        .px(12.0)
        .fill(look.field)
        .radius(8.0)
        .color(look.text)
        .on_edit(|w: &mut Window| &mut w.forward_note)
        .on_submit(|w: &mut Window, _| send(w));
    modal = modal.child(
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(w.message_input(note))
            .child(
                button(
                    look,
                    "forward/send",
                    &send_label,
                    Kind::Primary,
                    can_send.then_some(send as fn(&mut Window)),
                )
                .h(w.tap(40.0)),
            ),
    );
    backdrop("forward", modal.modal(true, close), close)
}

/// The list's height on the desktop: seven conversations and a part of the
/// next, which says there are more.
const LIST: f32 = 370.0;
const LIST_LEAST: f32 = 150.0;

fn close(w: &mut Window) {
    w.dispatch(Action::CloseForward);
}

/// A conversation to forward to, with its box to tick. Past the limit only
/// those ticked take a press.
fn place(w: &Window, forwarding: &Forwarding, room: &ChatRoom) -> El {
    let look = &w.look;
    let ticked = forwarding.chosen.contains(&room.id);
    let mut tick = el().size(22.0, 22.0).radius(6.0).center();
    tick = if ticked {
        tick.fill(look.accent)
            .child(icons::draw(&icons::CHECK, 16.0, look.on_accent))
    } else {
        tick.border(2.0, look.faint)
    };
    let mut line = places::place(w, room)
        .key(format!("forward/place/{}", room.id))
        .child(tick);
    if ticked {
        line = line.fill(look.active);
    }
    if !ticked && forwarding.chosen.len() >= FORWARD_LIMIT {
        return line.focusable(false).opacity(0.45);
    }
    let id = room.id.clone();
    line.hover(look.hover)
        .on_press(move |w: &mut Window| w.dispatch(Action::ChooseForward(id.clone())))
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
        } else if fwd.query.is_empty() && !self.told_forward_query.is_empty() {
            // Choosing a place ended the search.
            self.forward_search = TextEdit::new("");
            self.told_forward_query.clear();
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
