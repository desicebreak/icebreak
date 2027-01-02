//! Message actions live on the row they affect. The core owns the reply,
//! pending deletion and edit. Rune's edit field is separate from the draft.

mod toolbar;

use crate::message_menu::WindowMessageMenu;
use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, Compose, PickerAction};
use icebreak_model::chat::ChatMessage;
use icebreak_rune_kit::icons;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
use icebreak_text::i18n::{self, tr};
use rune::{El, TextEdit, Tx, col, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, button};
use icebreak_rune_kit::{look::type_, window::Window};
use icebreak_rune_plugins_ui::look::Part;

pub(crate) fn delete_prompt(w: &Window, message: &ChatMessage) -> El {
    let look = &w.look;
    let avatar = w
        .icon(message.avatar.as_deref(), 36., 18.)
        .unwrap_or_else(|| icebreak_rune_kit::widgets::initials(look, &message.author, 36.));
    let preview = row()
        .w_full()
        .gap(12.)
        .padding(12.)
        .radius(8.)
        .fill(look.chat)
        .child(avatar)
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(4.)
                .child(
                    text(message.author.clone())
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(
                    text(message.body.as_str())
                        .font(type_::ROW)
                        .color(look.text)
                        .wrap(),
                ),
        );
    let prompt = col()
        .key("delete/prompt")
        .w(w.card_width(440.))
        .h(w.card_height(300.))
        .padding(18.)
        .gap(12.)
        .modal(true, |w: &mut Window| w.dispatch(Action::CancelDelete))
        .radius(12.)
        .border(1., look.line)
        .fill(look.raised)
        .child(
            text(tr("Delete Message"))
                .font(type_::TITLE)
                .color(look.text),
        )
        .child(
            col()
                .grow(1.)
                .min_h(0.)
                .w_full()
                .gap(12.)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    text(tr("Are you sure you want to delete this message?"))
                        .font(type_::ROW)
                        .color(look.secondary)
                        .wrap(),
                )
                .child(preview)
                .child(icebreak_rune_kit::chrome::dialogs::delete_tip(w)),
        )
        .child(
            row()
                .w_full()
                .justify_end()
                .items_center()
                .gap(8.)
                .child(button(
                    look,
                    "delete/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w| w.dispatch(Action::CancelDelete)),
                ))
                .child(
                    button(
                        look,
                        "delete/confirm",
                        tr("Delete"),
                        Kind::Plain,
                        Some(|w| w.dispatch(Action::ConfirmDelete)),
                    )
                    .fill(look.danger),
                ),
        );
    col()
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .fill(icebreak_rune_kit::look::rgb(0).alpha(0.6))
        .child(prompt)
}

/// Whether the pointer is on `item` with Shift held, which shows all its menu has.
pub(super) fn shows_all(w: &Window, item: &str) -> bool {
    icebreak_rune_kit::message_shift::shown(w) && toolbar::over(w, item)
}

pub fn message(w: &Window, message: &ChatMessage, mut body: El, row_el: El) -> El {
    let item = &message.item;
    let look = &w.look;
    if message.deleted
        || !(message.can_edit
            || message.can_reply
            || message.can_delete
            || message.can_react
            || message.can_pin
            || message.can_forward)
    {
        if message.deleted {
            return row_el.child(body);
        }
        let target = item.clone();
        let row_el = if w.fingers() {
            row_el
        } else {
            toolbar::bare(w, message, row_el)
        };
        return row_el
            .on_secondary_press(move |w: &mut Window, press, tx| {
                w.felt(tx);
                w.open_message_menu(&target, (press.x, press.y));
            })
            .child(body);
    }
    if w.menu.as_ref() == Some(item) {
        let mut actions = row().gap(4.0).items_center().flex_wrap();
        let choice =
            |name: &str, label: &str, action: fn(String) -> Action, focus: Option<&'static str>| {
                let item = item.clone();
                let skippable = name == "delete";
                row()
                    .key(format!("action/{name}"))
                    .role("button")
                    .label(label)
                    .focusable(true)
                    .px(10.0)
                    .h(32.0)
                    .center()
                    .radius(6.0)
                    .fill(look.raised)
                    .hover(look.hover)
                    .child(text(label.to_owned()).font(type_::SMALL).color(look.text))
                    .on_press(move |w: &mut Window, tx: &mut Tx| {
                        w.menu = None;
                        w.dispatch(action(item.clone()));
                        // Shift skips the question, as the dialog says.
                        if skippable && tx.mods().shift {
                            w.dispatch(Action::ConfirmDelete);
                        }
                        if let Some(key) = focus {
                            tx.focus_when_shown(key, false);
                        }
                    })
            };
        if message.can_reply && !w.plugin_hides(Part::MessageReply) {
            actions = actions.child(choice(
                "reply",
                tr("Reply"),
                Action::Reply,
                Some("composer"),
            ));
        }
        if message.can_edit {
            actions = actions.child(choice("edit", tr("Edit"), Action::Edit, Some("edit/field")));
        }
        if can_add_reaction(w, message) {
            actions = actions.child(choice(
                "like",
                "👍",
                |item| Action::React {
                    item,
                    key: "👍".into(),
                },
                None,
            ));
        }
        if message.can_pin {
            let label = if message.pinned {
                tr("Unpin")
            } else {
                tr("Pin")
            };
            actions = actions.child(choice("pin", label, Action::PinMessage, None));
        }
        if message.can_forward {
            actions = actions.child(choice(
                "forward",
                tr("Forward"),
                Action::StartForward,
                Some("forward/search"),
            ));
        }
        if message.thread.is_none() && w.client.app.can_start_threads() {
            actions = actions.child(choice(
                "thread",
                tr("Create Thread"),
                |item| {
                    Action::Picker(PickerAction::NewThread {
                        message: Some(item),
                        from: icebreak_app_state::ThreadFrom::Message,
                    })
                },
                Some("new-thread/name"),
            ));
        }
        if message.can_delete {
            actions = actions.child(choice("delete", tr("Delete"), Action::RequestDelete, None));
        }
        body = body.child(actions);
    }
    let id: std::rc::Rc<str> = item.as_str().into();
    let id_menu = id.clone();
    let toggle = move |w: &mut Window, tx: &mut Tx| {
        if !w.fingers()
            && let Some(point) = tx.press_point()
        {
            w.open_message_menu(&id, (point.window_x, point.window_y));
            return;
        }
        w.menu = if w.menu.as_deref() == Some(id.as_ref()) {
            None
        } else {
            Some(id.to_string())
        };
    };
    let more = row()
        .key(format!("more/{item}"))
        .role("button")
        .label(tr("More"))
        .focusable(true)
        .size(26.0, 20.0)
        .center()
        .radius(5.0)
        .hover(look.active)
        .group_opacity(
            if w.menu.as_ref() == Some(item) || super::message_keys::keyed(w, item) {
                1.0
            } else {
                0.0
            },
            1.0,
        )
        .child(rune::icon(&icons::ELLIPSIS, 18.0).color(look.secondary))
        .on_press(toggle);
    let row_el = row_el
        .hover_group()
        .on_secondary_press(move |w: &mut Window, press, tx| {
            w.felt(tx);
            w.open_message_menu(&id_menu, (press.x, press.y));
        })
        .child(body);
    if w.plugin_hides(Part::MessageMore) {
        if w.fingers() {
            row_el
        } else {
            toolbar::bare(w, message, row_el)
        }
    } else if w.fingers() {
        row_el.child(more)
    } else {
        toolbar::attach(w, message, row_el, more)
    }
}

pub fn reply(w: &Window, composer: El) -> El {
    let Some(Compose::Reply {
        author, body, ping, ..
    }) = w.client.state().compose()
    else {
        return composer;
    };
    let look = &w.look;
    let label = i18n::fill(tr("Replying to {0}: {1}"), &[author, body]);
    col()
        .w_full()
        .child(
            row()
                .w_full()
                .px(16.0)
                .gap(8.0)
                .items_center()
                .child(
                    text(label)
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .grow(1.0)
                        .truncate(),
                )
                .child(icebreak_rune_composer::chrome::composer::ping_toggle(
                    w, *ping,
                ))
                .child(icebreak_rune_composer::chrome::composer::cancel_reply(w)),
        )
        .child(composer)
}

pub fn editor(w: &Window) -> El {
    let look = &w.look;
    let field = text_input(&w.editor, type_::BODY)
        .key("edit/field")
        .label(tr("Edit"))
        .w_full()
        .padding(10.0)
        .fill(look.field)
        .radius(6.0)
        .color(look.text)
        .on_edit(|w: &mut Window| &mut w.editor)
        .on_submit(|w: &mut Window, _| save(w));
    col()
        .w_full()
        .gap(4.0)
        .child(w.message_input(field))
        .child(if w.fingers() {
            phone_edit_buttons(w)
        } else {
            row()
                .gap(4.0)
                .child(hint(look, tr("escape to")))
                .child(hint_link(look, "edit/cancel", tr("cancel"), cancel))
                .child(hint(look, tr("\u{2022} enter to")))
                .child(hint_link(look, "edit/save", tr("save"), save))
        })
}

/// A phone has no Escape, and its Return adds a line.
fn phone_edit_buttons(w: &Window) -> El {
    let look = &w.look;
    row()
        .gap(8.0)
        .justify_end()
        .child(button(look, "edit/cancel", tr("Cancel"), Kind::Plain, Some(cancel)).h(w.tap(36.0)))
        .child(button(look, "edit/save", tr("Save"), Kind::Primary, Some(save)).h(w.tap(36.0)))
}

fn cancel(w: &mut Window) {
    w.dispatch(Action::CancelEdit);
}

fn hint(look: &icebreak_rune_kit::look::Look, words: &str) -> El {
    text(words).font(type_::SMALL).color(look.muted)
}

fn hint_link(
    look: &icebreak_rune_kit::look::Look,
    key: &str,
    words: &str,
    press: fn(&mut Window),
) -> El {
    row()
        .key(key)
        .role("button")
        .label(words)
        .focusable(true)
        .child(text(words).font(type_::SMALL).color(look.accent))
        .on_press(press)
}

fn save(w: &mut Window) {
    w.dispatch(Action::SetEditText(w.editor.text.clone()));
    w.dispatch(Action::SaveEdit);
}

pub trait WindowActions {
    fn sync_editor(&mut self);
}

impl WindowActions for Window {
    fn sync_editor(&mut self) {
        let edit = self.client.state().edit();
        if self.editing.as_ref() != edit.map(|e| &e.item) {
            self.editing = edit.map(|e| e.item.clone());
            self.editor = TextEdit::new(edit.map_or("", |e| e.text.as_str()));
        }
    }
}

pub(super) fn can_add_reaction(w: &Window, message: &ChatMessage) -> bool {
    use icebreak_model::chat::Reacts;
    let state = w.client.state();
    message.can_react
        && !w.plugin_hides(Part::MessageReact)
        && state
            .selected
            .as_deref()
            .is_some_and(|room| state.reacts_in(room) == Reacts::Any)
}
