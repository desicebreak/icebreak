//! Who reacted: a message's reactions down the left, the most first, and the
//! people who reacted with the one chosen, a page at a time as the list
//! nears its end; this account's own reaction, or as a moderator anyone's,
//! can be taken off. A poll's voters show in it too, by answer.

use icebreak_rune_kit::icons;
use std::ops::Range;

use icebreak_app_state::{Action, PickerAction, ReactionsWindow};
use icebreak_text::i18n::tr;
use rune::{El, GrowthSpec, ScrollSpec, col, el, row, text};

use icebreak_rune_kit::widgets::{avatar, line};
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

const ROW: f32 = 52.0;

pub fn view(w: &Window, window: &ReactionsWindow) -> El {
    let look = &w.look;
    let state = w.client.state();
    let mut pills = col().w(160.0).padding(8.0).gap(4.0);
    if window.poll {
        for answer in state.window_answers() {
            let key = answer.id.to_string();
            let name = match &answer.emoji {
                Some(emoji) => format!("{emoji} {}", answer.text),
                None => answer.text.clone(),
            };
            pills = pills.child(pill(w, key == window.key, name, answer.votes, key));
        }
    } else {
        for reaction in state.window_reactions() {
            let face = face(&reaction.key);
            pills = pills.child(pill(
                w,
                reaction.key == window.key,
                face,
                reaction.count,
                reaction.key.clone(),
            ));
        }
    }
    let people = col()
        .key("reactions/people")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            window.people.len(),
            ROW,
            |w: &Window, index| {
                w.client
                    .state()
                    .reactions
                    .as_ref()
                    .and_then(|window| window.people.get(index))
                    .map_or("".into(), |person| person.id.as_str().into())
            },
            |w: &Window, index| person(w, index),
        )
        .on_visible_rows(Window::reactors_visible);
    let mut list = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(people);
    if window.loading || state.more_reactors() {
        list = list.child(
            row().w_full().h(ROW).center().child(
                text(tr("Loading..."))
                    .font(type_::SMALL)
                    .color(look.secondary),
            ),
        );
    }
    if let Some(error) = &window.error {
        list = list.child(
            text(error.clone())
                .font(type_::SMALL)
                .color(look.secondary)
                .padding(16.0),
        );
    }
    let head = row()
        .w_full()
        .px(24.0)
        .py(12.0)
        .items_center()
        .child(
            text(if window.poll {
                tr("Votes")
            } else {
                tr("Reactions")
            })
            .font(type_::HERO)
            .color(look.text)
            .grow(1.0),
        )
        .child(
            row()
                .key("reactions/close")
                .role("button")
                .label(tr("Close"))
                .focusable(true)
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .hover(look.hover)
                .child(rune::icon(&icons::X, 18.0).color(look.secondary))
                .on_press(|w: &mut Window| {
                    w.dispatch(Action::Picker(PickerAction::CloseReactions));
                }),
        );
    let card = col()
        .key("reactions/window")
        .w(w.card_width(600.0))
        .h(w.card_height(480.0))
        .radius(12.0)
        .fill(look.sidebar)
        .child(head)
        .child(line(look))
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(
                    col()
                        .h_full()
                        .scroll(ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(pills),
                )
                .child(el().w(1.0).h_full().fill(look.line))
                .child(list),
        );
    icebreak_rune_kit::motion::layer(
        el().w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .child(
                el().key("reactions/backdrop")
                    .w_full()
                    .h_full()
                    .absolute(0.0, 0.0)
                    .fill(rgb(0x000000).alpha(0.55))
                    .on_press(|w: &mut Window| {
                        w.dispatch(Action::Picker(PickerAction::CloseReactions));
                    }),
            )
            .child(
                el().w_full()
                    .h_full()
                    .center()
                    .child(icebreak_rune_kit::motion::dialog(card)),
            ),
    )
}

/// A reaction's emoji, or `:name:` for a custom one.
fn face(key: &str) -> String {
    match key.split_once(':') {
        Some((name, _)) => format!(":{name}:"),
        None => key.to_owned(),
    }
}

/// A reaction's or an answer's row on the left: its emoji and name, and how
/// many.
fn pill(w: &Window, chosen: bool, name: String, count: usize, key: String) -> El {
    let look = &w.look;
    let label = name.clone();
    row()
        .key(format!("reactions/pill/{key}"))
        .role("button")
        .label(&label)
        .focusable(true)
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .fill(if chosen { look.active } else { look.sidebar })
        .hover(look.hover)
        .child(
            text(name)
                .font(type_::ROW)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
        .child(text(count.to_string()).font(type_::NAME).color(look.text))
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::Picker(PickerAction::ShowReactors(key.clone())));
        })
}

/// A person who reacted, with Remove Reaction for their own (or anyone's, as a
/// moderator).
fn person(w: &Window, index: usize) -> El {
    let look = &w.look;
    let Some(window) = &w.client.state().reactions else {
        return el();
    };
    let Some(person) = window.people.get(index) else {
        return el();
    };
    let face = avatar(
        w,
        (!person.avatar.is_empty()).then_some(person.avatar.as_str()),
        &person.name,
        32.0,
        None,
        look.sidebar,
    );
    let mut words = col().grow(1.0).shrink().min_w(0.0).child(
        text(person.name.clone())
            .font(type_::NAME)
            .color(look.text)
            .truncate(),
    );
    if !person.username.is_empty() {
        words = words.child(
            text(person.username.clone())
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    let mut line = row()
        .w_full()
        .h(ROW)
        .px(16.0)
        .gap(10.0)
        .items_center()
        .child(face)
        .child(words);
    if !window.poll && (person.me || window.can_remove) {
        let user = person.id.clone();
        line = line.child(
            row()
                .key(format!("reactions/remove/{}", person.id))
                .role("button")
                .label(tr("Remove Reaction"))
                .help(tr("Remove Reaction"))
                .focusable(true)
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .hover(look.hover)
                .child(rune::icon(&icons::X, 18.0).color(look.secondary))
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Picker(PickerAction::RemoveReactor(user.clone())));
                }),
        );
    }
    line
}

pub trait WindowReactions {
    /// The list of people neared its end: the next page comes, as in
    /// Discord's client.
    fn reactors_visible(&mut self, range: Range<usize>) -> bool;
    /// Asks for the pictures of the people and emoji the window shows.
    fn reactions_pictures(&mut self);
}

impl WindowReactions for Window {
    fn reactors_visible(&mut self, range: Range<usize>) -> bool {
        let state = self.client.state();
        let Some(window) = &state.reactions else {
            return false;
        };
        if window.loading || !state.more_reactors() || range.end + 2 < window.people.len() {
            return false;
        }
        self.dispatch(Action::Picker(PickerAction::MoreReactors));
        false
    }

    fn reactions_pictures(&mut self) {
        let state = self.client.state();
        let Some(window) = &state.reactions else {
            return;
        };
        let emoji = state
            .message(&window.item)
            .into_iter()
            .flat_map(|message| message.emoji.iter().map(|emoji| emoji.picture.as_str()));
        let people = window.people.iter().map(|person| person.avatar.as_str());
        let urls = self.missing(people.chain(emoji));
        self.load(urls);
    }
}
