//! A right click on a message: what one may do with it, as Discord's menu
//! lists it, with the keys that do each from the menu. Add Reaction opens
//! the emoji picker for it; View Reactions, who reacted.

use crate::message_quick::WindowMessageQuick;
use icebreak_app_account::prelude::*;
use icebreak_rune_composer::picker::WindowPicker2;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::surfaces::WindowPluginsLookSurfaces;
use std::borrow::Cow;

use icebreak_app_state::{Action, CommandTarget, OverlayAction, PickerAction, ThreadFrom};
use icebreak_model::chat::{ChatMessage, Delivery, Reacts};
use icebreak_text::i18n::tr;
use rune::{Align, El, Side, Tx, col, el, row, text};

mod saved;
mod share;

use super::message_extras::{EPHEMERAL, LOADING};
use icebreak_rune_composer::picker::PickerTarget;
pub use icebreak_rune_kit::ui::message_menu::Menu;
use icebreak_rune_kit::{icons, look::type_, window::Window};

mod read_report;

const WIDTH: f32 = 222.0;

/// What a row does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    AddReaction,
    ViewReactions,
    Edit,
    Reply,
    Forward,
    NewThread,
    ViewThread,
    CopyText,
    CopySelection,
    Bookmark,
    Remind,
    EndPoll,
    Pin,
    Apps,
    MarkUnread,
    CopyLink,
    Delete,
    CopyId,
    ShareText,
    ShareLink,
    Speak,
    Report,
    /// A row a plugin adds.
    Plugin,
}

struct Row {
    act: Act,
    key: Cow<'static, str>,
    label: Cow<'static, str>,
    /// Whose row a plugin's is, or what a changed one was.
    subtitle: Option<String>,
    /// What a plugin's row tells its plugin (`Window::plugin_menu_row`).
    plugin: String,
    /// The built-in action icon or the icon supplied by a plugin.
    icon: Option<&'static rune::Icon>,
    /// The letter, or "Del", that does it from the menu.
    shortcut: Option<&'static str>,
    danger: bool,
    separated: bool,
}

fn row_of(act: Act, key: &'static str, label: &'static str, shortcut: Option<&'static str>) -> Row {
    Row {
        act,
        key: key.into(),
        label: label.into(),
        subtitle: None,
        plugin: String::new(),
        icon: match act {
            Act::AddReaction => Some(&icons::SMILE_PLUS),
            Act::ViewReactions => Some(&icons::SMILE),
            Act::Edit => Some(&icons::PENCIL),
            Act::Reply => Some(&icons::REPLY),
            Act::Forward => Some(&icons::FORWARD),
            Act::NewThread | Act::ViewThread => Some(&icons::THREAD),
            Act::CopyText | Act::CopySelection => Some(&icons::COPY),
            Act::Bookmark => Some(&icons::BOOKMARK),
            Act::Remind => Some(&icons::CLOCK),
            Act::EndPoll => Some(&icons::CHART_BAR),
            Act::Pin => Some(&icons::PIN),
            Act::Apps => Some(&icons::APPS),
            Act::MarkUnread => Some(&icons::INBOX),
            Act::CopyLink => Some(&icons::CHAIN),
            Act::Delete => Some(&icons::TRASH),
            Act::CopyId => Some(&icons::ID),
            Act::Speak => Some(&icons::SPEAK),
            Act::Report => Some(&icons::FLAG),
            Act::ShareText | Act::ShareLink => Some(&icons::SHARE),
            Act::Plugin => None,
        },
        shortcut,
        danger: false,
        separated: matches!(act, Act::Reply | Act::CopyText),
    }
}

impl icebreak_rune_plugins_ui::look::Editable for Row {
    fn name(&self) -> Option<&'static str> {
        match self.act {
            Act::Pin => Some("pin"),
            Act::CopyLink => Some("copy-link"),
            Act::CopyId => Some("copy-id"),
            _ => None,
        }
    }

    fn relabel(&mut self, label: &str, credit: String) {
        self.label = Cow::Owned(label.to_owned());
        if self.subtitle.is_none() {
            self.subtitle = Some(credit);
        }
    }
}

pub trait WindowMessageMenu {
    /// Opens the menu of the message `item`, at the pointer's place.
    fn open_message_menu(&mut self, item: &str, at: (f32, f32));
}

impl WindowMessageMenu for Window {
    fn open_message_menu(&mut self, item: &str, at: (f32, f32)) {
        self.menu = None;
        let mut menu = Menu::new(item.to_owned(), at, self.areas.messages.selected.clone());
        menu.quick = self.quick_reactions(item);
        self.areas.messages.menu = Some(menu);
        // Its Apps follow the permissions as they are now.
        self.dispatch(Action::Overlay(OverlayAction::AskAppCommands));
        // Whether it's bookmarked, if that isn't known yet.
        self.dispatch(Action::Saved(icebreak_app_state::SavedAction::Load));
    }
}

/// What one may do with `message`, as Discord's menu lists it.
fn rows(w: &Window, message: &ChatMessage) -> Vec<Row> {
    let state = w.client.state();
    let sent = message.delivery == Delivery::default();
    let room = state.selected.as_deref();
    let writes = true;
    let mut rows = Vec::new();
    if message.deleted {
        return rows;
    }
    if message.can_react && room.is_some_and(|room| state.reacts_in(room) == Reacts::Any) {
        rows.push(row_of(
            Act::AddReaction,
            "add-reaction",
            tr("Add Reaction"),
            Some("A"),
        ));
    }
    if !message.reactions.is_empty() {
        rows.push(row_of(
            Act::ViewReactions,
            "view-reactions",
            tr("View Reactions"),
            None,
        ));
    }
    if message.can_edit && writes {
        rows.push(row_of(Act::Edit, "edit", tr("Edit Message"), Some("E")));
    }
    if message.can_reply && writes {
        rows.push(row_of(Act::Reply, "reply", tr("Reply"), Some("R")));
    }
    if message.can_forward {
        rows.push(row_of(Act::Forward, "forward", tr("Forward"), Some("F")));
    }
    // A message someone wrote starts a thread, or leads to its own.
    if w.client.app.can_start_threads()
        && message.can_reply
        && sent
        && message.thread.is_none()
        && !crate::aside::holds(w, &message.item)
    {
        rows.push(row_of(
            Act::NewThread,
            "new-thread",
            tr("Create Thread"),
            Some("T"),
        ));
    }
    if message.can_reply && message.thread.is_some() {
        rows.push(row_of(
            Act::ViewThread,
            "view-thread",
            tr("View Thread"),
            Some("T"),
        ));
    }
    if !message.body.is_empty() {
        rows.push(row_of(
            Act::CopyText,
            "copy-text",
            tr("Copy Text"),
            Some("C"),
        ));
    }
    saved::rows(w, message, &mut rows);
    if w.areas
        .messages
        .menu
        .as_ref()
        .is_some_and(|menu| menu.selected.is_some())
    {
        rows.push(row_of(
            Act::CopySelection,
            "copy-selection",
            tr("Copy Selection"),
            None,
        ));
    }
    if message.poll.as_ref().is_some_and(|poll| poll.can_end) {
        rows.push(row_of(Act::EndPoll, "end-poll", tr("End Poll Now"), None));
    }
    if message.can_pin && sent {
        rows.push(row_of(
            Act::Pin,
            "pin",
            if message.pinned {
                tr("Unpin Message")
            } else {
                tr("Pin Message")
            },
            Some("P"),
        ));
    }
    // The apps' message commands, beside it as Discord's are; not on an
    // answer only this account sees or one still to come.
    if sent
        && message.flags & (EPHEMERAL | LOADING) == 0
        && room.is_some_and(|room| !apps(w, room).is_empty())
    {
        rows.push(row_of(Act::Apps, "apps", tr("Apps"), None));
    }
    if w.client.app.marks_unread(&message.item) {
        rows.push(row_of(
            Act::MarkUnread,
            "mark-unread",
            tr("Mark Unread"),
            Some("U"),
        ));
    }
    let link = state.message_link(&message.item).is_some();
    if link {
        rows.push(row_of(
            Act::CopyLink,
            "copy-link",
            tr("Copy Message Link"),
            Some("L"),
        ));
    }
    rows.extend(read_report::speak(w, message));
    if message.can_delete && writes {
        rows.push(Row {
            danger: true,
            separated: true,
            ..row_of(Act::Delete, "delete", tr("Delete Message"), Some(tr("Del")))
        });
    }
    rows.extend(read_report::report(w, message));
    // Last, as Discord's client puts it.
    if link {
        rows.push(Row {
            separated: true,
            ..row_of(Act::CopyId, "copy-id", tr("Copy Message ID"), None)
        });
    }
    if message.pinned
        && let Some(pin) = rows.iter_mut().find(|r| r.act == Act::Pin)
    {
        pin.icon = Some(&icons::PIN_OFF);
    }
    share::rows(w, message, &mut rows);
    // What plugins change in it, and the rows they add, under a line.
    if !rows.is_empty() {
        let added = w.plugin_edit_message_rows(message, &mut rows);
        for (at, added) in added.into_iter().enumerate() {
            rows.push(Row {
                key: Cow::Owned(format!("plugin/{at}")),
                label: added.label,
                subtitle: added.subtitle,
                plugin: added.key,
                icon: added.icon,
                separated: added.separated,
                ..row_of(Act::Plugin, "", "", None)
            });
        }
    }
    rows
}

/// The open room's apps' message commands, as (command, name, app).
fn apps(w: &Window, room: &str) -> Vec<(String, String, String)> {
    w.client
        .app
        .commands_for_target(room, CommandTarget::Message)
        .into_iter()
        .map(|command| (command.command, command.name, command.app_name))
        .collect()
}

pub fn view(w: &Window, menu: &Menu) -> El {
    let look = &w.look;
    let state = w.client.state();
    let Some(message) = state.message(&menu.item) else {
        return el();
    };
    let mut list = col().w_full();
    if let Some(quick) = super::message_quick::view(w, &menu.item, &menu.quick) {
        list = list.child(quick);
    }
    for (index, entry) in rows(w, message).into_iter().enumerate() {
        if index > 0 && entry.separated {
            list = list.child(el().w_full().h(1.0).my(8.0).fill(look.line));
        }
        let (act, item) = (entry.act, menu.item.clone());
        let plugin = entry.plugin.clone();
        let ink = if entry.danger { look.danger } else { look.text };
        let mut line = row()
            .key(format!("message-menu/{}", entry.key))
            .role("menuitem")
            .label(entry.label.as_ref())
            .focusable(true)
            .w_full()
            .min_h(36.0)
            .px(8.0)
            .items_center()
            .radius(8.0)
            .hover(if entry.danger {
                look.danger.alpha(0.15)
            } else {
                look.active
            })
            .gap(8.0)
            .children(entry.icon.map(|icon| {
                let ink = if entry.danger { ink } else { look.secondary };
                rune::icon(icon, 20.0).color(ink)
            }))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(
                        text(entry.label.to_string())
                            .font(type_::CONTEXT)
                            .color(ink)
                            .truncate(),
                    )
                    .children(entry.subtitle.as_ref().map(|credit| {
                        text(credit.clone())
                            .font(type_::SMALL)
                            .color(look.muted)
                            .truncate()
                    })),
            );
        if matches!(act, Act::AddReaction | Act::Apps | Act::Remind) {
            let chevron = if act == Act::Apps && menu.apps || act == Act::Remind && menu.remind {
                &icons::CHEVRON_DOWN
            } else {
                &icons::CHEVRON_RIGHT
            };
            line = line.child(icons::draw(chevron, 16.0, look.secondary));
        }
        list = list.child(line.on_press(move |w: &mut Window, tx: &mut Tx| {
            if act == Act::Plugin {
                w.areas.messages.menu = None;
                w.plugin_menu_row(&plugin);
            } else {
                run(w, tx, act, &item);
            }
        }));
        if act == Act::Apps && menu.apps {
            list = list.child(app_rows(w, &menu.item));
        }
        if act == Act::Remind && menu.remind {
            list = list.child(saved::reminder_rows(w, &menu.item));
        }
    }
    // Where it was opened, sliding up as far as it takes to show whole.
    let list = icebreak_rune_kit::widgets::menu_panel(look, "message-menu", WIDTH, list);
    let at = menu.at;
    el().w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .child(
            el().key("message-menu/backdrop")
                .w_full()
                .h_full()
                .absolute(0.0, 0.0)
                .on_press(|w: &mut Window| w.areas.messages.menu = None)
                .on_secondary_press(|w: &mut Window, _, _| w.areas.messages.menu = None),
        )
        .child(list.anchored_rect_fit([at.0, at.1, 1.0, 1.0], Side::Right, Align::Start, 0.0))
}

/// The apps' commands, under the Apps row.
fn app_rows(w: &Window, item: &str) -> El {
    let look = &w.look;
    let mut list = col().w_full().pl(12.0).gap(2.0);
    let Some(room) = w.client.state().selected.as_deref() else {
        return list;
    };
    for (command, name, app) in apps(w, room) {
        let target = item.to_owned();
        let key = command.clone();
        list = list.child(
            row()
                .key(format!("message-menu/app/{command}"))
                .role("menuitem")
                .label(&name)
                .focusable(true)
                .w_full()
                .h(32.0)
                .px(8.0)
                .gap(8.0)
                .items_center()
                .radius(4.0)
                .hover(look.active)
                .child(text(name).font(type_::ROW).color(look.text).truncate())
                .child(text(app).font(type_::SMALL).color(look.muted).truncate())
                .on_press(move |w: &mut Window| {
                    w.areas.messages.menu = None;
                    w.dispatch(Action::Overlay(OverlayAction::RunAppCommand {
                        command: key.clone(),
                        target: Some(target.clone()),
                    }));
                }),
        );
    }
    list
}

/// A row was pressed, or its key.
fn run(w: &mut Window, tx: &mut Tx, act: Act, item: &str) {
    if matches!(act, Act::Apps | Act::Remind) {
        if let Some(menu) = &mut w.areas.messages.menu {
            let open = if act == Act::Apps {
                &mut menu.apps
            } else {
                &mut menu.remind
            };
            *open = !*open;
        }
        return;
    }
    let selected = w
        .areas
        .messages
        .menu
        .as_mut()
        .and_then(|menu| menu.selected.take());
    w.areas.messages.menu = None;
    let state = w.client.state();
    let Some(message) = state.message(item) else {
        return;
    };
    let link = state.message_link(item);
    let (body, thread) = (
        message.body.clone(),
        message.thread.as_ref().map(|t| t.room.clone()),
    );
    let item = item.to_owned();
    match act {
        Act::AddReaction => w.open_emoji_picker_for(PickerTarget::React(item)),
        Act::ViewReactions => w.dispatch(Action::Picker(PickerAction::ShowReactions {
            item,
            key: None,
        })),
        Act::Edit => {
            w.dispatch(Action::Edit(item));
            tx.focus_when_shown("edit/field", false);
        }
        Act::Reply => {
            // A reply goes to the room its message is in, so its words do too.
            let field = if crate::aside::holds(w, &item) {
                "aside/composer"
            } else {
                "composer"
            };
            w.dispatch(Action::Reply(item));
            tx.focus_when_shown(field, false);
        }
        Act::Forward => {
            w.dispatch(Action::StartForward(item));
            tx.focus_when_shown("forward/search", false);
        }
        Act::NewThread => {
            w.dispatch(Action::Picker(PickerAction::NewThread {
                message: Some(item),
                from: ThreadFrom::Message,
            }));
            tx.focus_when_shown("new-thread/name", false);
        }
        Act::ViewThread => {
            if let Some(room) = thread {
                w.dispatch(Action::OpenAside(room));
            }
        }
        Act::CopyText => tx.copy(&body),
        Act::CopySelection => {
            if let Some(selected) = selected {
                tx.copy(&selected);
            }
        }
        Act::Bookmark => saved::bookmark(w, item),
        Act::EndPoll => w.dispatch(Action::AskEndPoll(item)),
        Act::Pin => w.dispatch(Action::PinMessage(item)),
        Act::MarkUnread => w.dispatch(Action::MarkUnread(item)),
        Act::CopyLink => {
            if let Some((link, _)) = link {
                tx.copy(&link);
            }
        }
        Act::CopyId => {
            if let Some((_, id)) = link {
                tx.copy(&id);
            }
        }
        Act::Delete => {
            w.dispatch(Action::RequestDelete(item));
            if tx.mods().shift {
                w.dispatch(Action::ConfirmDelete);
            }
        }
        Act::ShareText => w.share_text(body),
        Act::ShareLink => {
            if let Some((link, _)) = link {
                w.share_text(link);
            }
        }
        Act::Speak | Act::Report => read_report::run(w, act, item),
        Act::Apps | Act::Remind | Act::Plugin => {}
    }
}

pub trait WindowMessageMenu2 {
    /// A key pressed while a message's menu is open does its row's shortcut:
    /// a letter, or Delete or Backspace for Delete Message. True when it did.
    fn message_menu_key(&mut self, event: &rune::KeyEvent, tx: &mut Tx) -> bool;
    /// Does the row of `item`'s menu whose key is `wanted`, as the menu's
    /// letter does, open or not. True when there was one.
    fn message_key_act(&mut self, item: &str, wanted: &str, tx: &mut Tx) -> bool;
}

impl WindowMessageMenu2 for Window {
    fn message_menu_key(&mut self, event: &rune::KeyEvent, tx: &mut Tx) -> bool {
        let Some(menu) = &self.areas.messages.menu else {
            return false;
        };
        if event.mods.primary() || event.mods.alt {
            return false;
        }
        if let rune::Key::Text(text) = &event.key
            && let Some(quick) = self.quick_for_digit(&menu.quick, text)
        {
            let (item, key) = (menu.item.clone(), quick.key.clone());
            super::message_quick::react(self, tx, &item, &key);
            return true;
        }
        let wanted = match &event.key {
            rune::Key::Text(text) => text.to_uppercase(),
            rune::Key::Delete | rune::Key::Backspace => "Del".to_owned(),
            _ => return false,
        };
        let item = menu.item.clone();
        self.message_key_act(&item, &wanted, tx)
    }

    fn message_key_act(&mut self, item: &str, wanted: &str, tx: &mut Tx) -> bool {
        let Some(message) = self.client.state().message(item) else {
            return false;
        };
        let Some(act) = rows(self, message)
            .into_iter()
            .find(|row| row.shortcut == Some(wanted))
            .map(|row| row.act)
        else {
            return false;
        };
        run(self, tx, act, item);
        true
    }
}
