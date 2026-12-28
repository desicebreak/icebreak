//! The pieces Server Settings' pages are made of, in the kit's
//! style: a page's title, a group's heading and note, a switch, a list of
//! options, a dropdown, a text field and an error line. Each control that
//! changes something takes the [`Action`] it sends, so a page reads as the
//! core's choices.

use crate::{icons, motion};
use icebreak_app_state::Action;
use rune::{Align, Color, El, TextEdit, col, el, row, text, text_input};

use crate::ui::server_settings::Drop;

/// What a control sends: built again each press, as `Action` isn't `Clone`.
pub type Press = std::rc::Rc<dyn Fn() -> Action>;

/// A press sending `input` wrapped as `wrap` does, such as
/// `act(MemberInput::Page(2), |input| Action::Settings(SettingsAction::Members(input)))`.
pub fn act<T: Clone + 'static>(input: T, wrap: fn(T) -> Action) -> Press {
    std::rc::Rc::new(move || wrap(input.clone()))
}
use crate::{
    look::{Look, rgb, type_},
    window::Window,
};

/// A group's title over its parts, as Settings' cards have theirs.
pub fn title(look: &Look, words: &str) -> El {
    row()
        .min_h(40.0)
        .items_center()
        .child(text(words.to_owned()).font(type_::CARD).color(look.text))
}

/// A field's label, or the title of a list in a page or dialog.
pub fn heading(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::HEAD)
        .color(look.text)
        .w_full()
        .wrap()
}

pub fn note(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::SMALL)
        .color(look.muted)
        .w_full()
        .wrap()
}

/// How many characters a field still takes, at its end, once few are left.
pub fn left(look: &Look, left: i64) -> El {
    const FEW: i64 = 50;
    if left > FEW {
        return el().h(0.0);
    }
    row().w_full().justify_end().child(
        text(left.to_string())
            .font(type_::SMALL)
            .color(if left < 0 { look.danger } else { look.muted }),
    )
}

/// What went wrong, in the dialog or panel it went wrong in.
pub fn error(look: &Look, words: &str) -> El {
    row()
        .w_full()
        .gap(6.0)
        .child(icons::draw(&icons::TRIANGLE_ALERT, 16.0, look.danger))
        .child(
            text(words.to_owned())
                .font(type_::SMALL)
                .color(look.danger)
                .grow(1.0)
                .wrap(),
        )
}

/// A heading over what it's about.
pub fn group(parts: impl IntoIterator<Item = El>) -> El {
    parts
        .into_iter()
        .fold(col().w_full().gap(8.0), |group, part| group.child(part))
}

/// A switch's track and knob, lit while it's on.
pub fn track(look: &Look, on: bool) -> El {
    // The knob is drawn across from where it's laid out, so sliding it lays
    // nothing out again.
    let across = if on { 20.0 } else { 0.0 };
    row()
        .size(44.0, 24.0)
        .px(3.0)
        .radius(12.0)
        .items_center()
        .fill(if on { look.accent } else { look.cover() })
        .child(
            el().size(18.0, 18.0)
                .radius(9.0)
                .fill(rgb(0xffffff))
                .offset(across, 0.0)
                .offset_motion(motion::CONTROL),
        )
}

/// A switch with its label, the description under it, and, when it can't
/// be changed, why.
pub fn switch(
    look: &Look,
    key: impl Into<String>,
    label: &str,
    description: Option<&str>,
    on: bool,
    press: Option<Press>,
) -> El {
    let switch = switch_row(look, key.into(), label, description, on, press.is_some());
    match press {
        Some(action) => switch.on_press(move |w: &mut Window| w.dispatch(action())),
        None => switch,
    }
}

/// A switch the window keeps itself, such as a dialog's before it's saved.
pub fn window_switch(
    look: &Look,
    key: impl Into<String>,
    label: &str,
    description: Option<&str>,
    on: bool,
    press: fn(&mut Window),
) -> El {
    switch_row(look, key.into(), label, description, on, true).on_press(press)
}

fn switch_row(
    look: &Look,
    key: String,
    label: &str,
    description: Option<&str>,
    on: bool,
    enabled: bool,
) -> El {
    let mut words = col().grow(1.0).min_w(0.0).gap(4.0).child(
        text(label.to_owned())
            .font(type_::ROW)
            .color(if enabled { look.text } else { look.muted })
            .w_full()
            .wrap(),
    );
    if let Some(description) = description {
        words = words.child(note(look, description));
    }
    row()
        .key(key)
        .role("switch")
        .label(label)
        .focusable(enabled)
        .w_full()
        .py(8.0)
        .gap(12.0)
        .items_center()
        .child(words)
        .child(track(look, on))
}

/// One of a list of options: its title, what it means, its colour.
pub struct Choice {
    pub title: String,
    pub meaning: Option<String>,
    pub colour: Option<Color>,
    /// None while it can't be chosen.
    pub action: Option<Press>,
}

/// Options down the page, the chosen one marked, as Safety Setup lists its
/// levels.
pub fn options(look: &Look, key: &str, choices: Vec<Choice>, chosen: Option<usize>) -> El {
    let mut list = col().w_full().gap(6.0);
    for (index, choice) in choices.into_iter().enumerate() {
        let selected = chosen == Some(index);
        let enabled = choice.action.is_some();
        let dot = icons::radio(look, selected);
        let ink = if enabled { look.text } else { look.muted };
        let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(
            text(choice.title.clone())
                .font(type_::NAME)
                .color(choice.colour.filter(|_| enabled).unwrap_or(ink))
                .w_full()
                .wrap(),
        );
        if let Some(meaning) = &choice.meaning {
            words = words.child(note(look, meaning));
        }
        let mut option = row()
            .key(format!("{key}/{index}"))
            .role("radio")
            .label(choice.title.as_str())
            .focusable(enabled)
            .w_full()
            .px(12.0)
            .py(10.0)
            .gap(12.0)
            .items_center()
            .radius(8.0)
            .fill(if selected { look.active } else { look.raised })
            .child(dot)
            .child(words);
        if let Some(action) = choice.action {
            option = option
                .hover(look.hover)
                .on_press(move |w: &mut Window| w.dispatch(action()));
        }
        list = list.child(option);
    }
    list
}

/// Choices side by side in one card, the chosen one filled.
pub fn segments(w: &Window, key: &str, labels: &[&str], chosen: usize, actions: Vec<Press>) -> El {
    let segments = labels.iter().enumerate().map(|(index, label)| {
        crate::segments::Segment::new(format!("{key}/{index}"), *label, index == chosen)
    });
    crate::segments::wide(w, segments, move |w, at| {
        if let Some(action) = actions.get(at) {
            w.dispatch(action());
        }
    })
}

/// A dropdown: the chosen label, opening the list under it. Each item
/// sends its action and closes the list.
pub fn dropdown(
    w: &Window,
    drop: Drop,
    labels: Vec<String>,
    chosen: usize,
    actions: Vec<Press>,
    enabled: bool,
) -> El {
    let look = &w.look;
    let open = enabled && w.server_settings_ui.open == Some(drop);
    let shown = labels.get(chosen).cloned().unwrap_or_default();
    let key = drop.key();
    let mut button = row()
        .key(format!("server-settings/{key}"))
        .role("button")
        .label(shown.as_str())
        .focusable(enabled)
        .w_full()
        .h(40.0)
        .px(12.0)
        .items_center()
        .radius(6.0)
        .fill(look.field)
        .child(
            text(shown)
                .font(type_::ROW)
                .color(if enabled { look.text } else { look.muted })
                .grow(1.0)
                .truncate(),
        )
        .child(
            rune::icon(
                if open {
                    &icons::CHEVRON_UP
                } else {
                    &icons::CHEVRON_DOWN
                },
                16.0,
            )
            .color(look.muted),
        );
    if enabled {
        button = button.hover(look.hover).on_press(move |w: &mut Window| {
            let ui = &mut w.server_settings_ui;
            ui.open = (ui.open != Some(drop)).then_some(drop);
        });
    }
    let mut dropdown = col().w_full().gap(4.0).child(button);
    if open {
        let mut list = col()
            .w_full()
            .padding(4.0)
            .gap(2.0)
            .radius(6.0)
            .fill(look.raised);
        for (index, (label, action)) in labels.into_iter().zip(actions).enumerate() {
            let selected = index == chosen;
            list = list.child(
                row()
                    .key(format!("server-settings/{key}/{index}"))
                    .role("option")
                    .label(label.as_str())
                    .focusable(true)
                    .w_full()
                    .h(32.0)
                    .px(10.0)
                    .items_center()
                    .radius(4.0)
                    .fill(if selected { look.active } else { look.raised })
                    .hover(look.hover)
                    .on_press(move |w: &mut Window| {
                        w.server_settings_ui.open = None;
                        w.dispatch(action());
                    })
                    .child(text(label).font(type_::ROW).color(look.text).truncate()),
            );
        }
        dropdown = dropdown.child(list);
    }
    dropdown
}

/// A one-line text field over `edit`, which `field` finds again.
pub fn field(
    look: &Look,
    edit: &TextEdit,
    key: &str,
    label: &str,
    placeholder: &str,
    find: fn(&mut Window) -> &mut TextEdit,
) -> El {
    text_input(edit, type_::ROW)
        .key(key)
        .label(label)
        .placeholder(placeholder, look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(40.0)
        .px(12.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(find)
}

/// Previous and Next under a list shown a page at a time, with where it is.
pub fn pager(look: &Look, key: &str, page: usize, pages: usize, go: fn(usize) -> Action) -> El {
    let step = |label: &str, to: Option<usize>, side: &str| {
        let mut step = row()
            .key(format!("{key}/{side}"))
            .role("button")
            .label(label)
            .focusable(to.is_some())
            .h(32.0)
            .px(12.0)
            .center()
            .radius(6.0)
            .fill(look.raised)
            .child(
                text(label.to_owned())
                    .font(type_::SMALL)
                    .color(if to.is_some() { look.text } else { look.muted }),
            );
        if let Some(to) = to {
            step = step
                .hover(look.hover)
                .on_press(move |w: &mut Window| w.dispatch(go(to)));
        }
        step
    };
    row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(step(
            icebreak_text::i18n::tr("Previous"),
            page.checked_sub(1),
            "previous",
        ))
        .child(
            text(icebreak_text::i18n::fill(
                icebreak_text::i18n::tr("Page {0} of {1}"),
                &[&(page + 1), &pages.max(1)],
            ))
            .font(type_::SMALL)
            .color(look.muted)
            .grow(1.0)
            .align(Align::Center),
        )
        .child(step(
            icebreak_text::i18n::tr("Next"),
            (page + 1 < pages).then_some(page + 1),
            "next",
        ))
}

/// A compact button that only presses while `enabled`; dimmed otherwise.
pub fn gated(
    enabled: bool,
    look: &Look,
    key: impl Into<String>,
    label: impl Into<String>,
    kind: crate::widgets::Kind,
    press: impl Fn(&mut Window) + 'static,
) -> El {
    if enabled {
        return crate::widgets::small_button(look, key, label, kind, press);
    }
    let label = label.into();
    row()
        .key(key.into())
        .h(30.0)
        .px(10.0)
        .center()
        .radius(6.0)
        .fill(look.raised.alpha(0.5))
        .child(text(label).font(type_::SMALL).color(look.muted))
}
