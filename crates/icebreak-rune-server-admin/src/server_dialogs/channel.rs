//! Making, copying or deleting a channel or category, and a thread's or
//! post's title, tags and archiving: where it goes or what deleting does, a
//! new channel's kind, the name, and the button.

use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{Action, ChannelAsk, ChannelDialog, POST_TAGS, PlaceAction};
use icebreak_model::chat::{ChannelKind, ChannelSettings, Permission};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, Tx, col, row, text, text_input};

use super::{WIDE, checkbox, frame};
use icebreak_rune_kit::{
    form, icons,
    look::type_,
    widgets::{Kind, button, typed_first},
    window::Window,
};

pub fn channel_modal(w: &Window, asked: &ChannelDialog) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let category = asked.kind == ChannelKind::Category;
    let room = match &asked.ask {
        ChannelAsk::EditThread(room)
        | ChannelAsk::EditThreadTags(room)
        | ChannelAsk::ArchiveThread { room, .. }
        | ChannelAsk::Delete(room) => Some(room.as_str()),
        _ => None,
    };
    let thread = room.is_some_and(|room| app.is_thread(room));
    let thing = if room.is_some_and(|room| thread && app.is_forum_post(room)) {
        tr("post")
    } else if thread {
        tr("thread")
    } else if category {
        tr("category")
    } else {
        tr("channel")
    };
    let named = |name: &str| {
        if asked.kind == ChannelKind::Text && !thread {
            format!("#{name}")
        } else {
            name.to_owned()
        }
    };
    let (title, detail, confirm) = match &asked.ask {
        ChannelAsk::Create { .. } => (
            i18n::fill(tr("Create {}"), &[&thing]),
            if asked.name.is_empty() {
                i18n::fill(tr("In {}"), &[&asked.server_name])
            } else {
                i18n::fill(tr("In {}"), &[&asked.name])
            },
            i18n::fill(tr("Create {}"), &[&thing]),
        ),
        ChannelAsk::Duplicate(_) => (
            tr("Duplicate channel").to_owned(),
            i18n::fill(
                tr("A copy of {}, with its settings and permissions, in the same category."),
                &[&named(&asked.name)],
            ),
            tr("Create channel").to_owned(),
        ),
        ChannelAsk::EditThread(_) => (
            i18n::fill(tr("Edit {}"), &[&thing]),
            String::new(),
            tr("Save").to_owned(),
        ),
        ChannelAsk::EditThreadTags(_) => (
            tr("Edit tags").to_owned(),
            String::new(),
            tr("Save").to_owned(),
        ),
        ChannelAsk::ArchiveThread { archived, .. } => {
            let verb = if *archived {
                tr("Close {}")
            } else {
                tr("Reopen {}")
            };
            (
                i18n::fill(verb, &[&thing]),
                asked.name.clone(),
                i18n::fill(verb, &[&thing]),
            )
        }
        ChannelAsk::Delete(_) => (
            i18n::fill(tr("Delete {}"), &[&thing]),
            i18n::fill(
                tr("Are you sure you want to delete {}? This cannot be undone."),
                &[&named(&asked.name)],
            ),
            i18n::fill(tr("Delete {}"), &[&thing]),
        ),
    };
    let deleting = matches!(asked.ask, ChannelAsk::Delete(_));
    let ready = !asked.saving;
    let mut body = Vec::new();
    if !detail.is_empty() {
        body.push(form::note(look, &detail));
    }
    if matches!(asked.ask, ChannelAsk::Create { .. }) && !category {
        body.extend([
            form::heading(look, tr("CHANNEL TYPE")),
            kinds(w, asked.community, w.servers_ui.channel_kind),
        ]);
    }
    if let ChannelAsk::EditThreadTags(room) = &asked.ask
        && let Some((info, _)) = app.thread_tags(room)
    {
        let manages = app.may(room, Permission::ManageThreads);
        let picked = &w.areas.servers.tags;
        let mut list = col()
            .w_full()
            .gap(8.0)
            .max_h(280.0)
            .scroll(rune::ScrollSpec {
                stick_bottom: false,
            });
        for tag in info.tags {
            let selected = picked.contains(&tag.id);
            let enabled =
                ready && (manages || !tag.moderated) && (selected || picked.len() < POST_TAGS);
            let id = tag.id.clone();
            let mut item = row()
                .key(format!("channel-dialog/tag/{}", tag.id))
                .role("checkbox")
                .label(tag.name.as_str())
                .focusable(enabled)
                .w_full()
                .gap(10.0)
                .items_center()
                .child(checkbox(look, selected))
                .child(
                    text(tag.name)
                        .font(type_::ROW)
                        .color(if enabled { look.text } else { look.muted })
                        .grow(1.0)
                        .truncate(),
                );
            if enabled {
                item = item.on_press(move |w: &mut Window| {
                    let tags = &mut w.areas.servers.tags;
                    if let Some(at) = tags.iter().position(|picked| picked == &id) {
                        tags.remove(at);
                    } else {
                        tags.push(id.clone());
                    }
                });
            }
            list = list.child(item);
        }
        body.push(list);
    }
    if matches!(
        asked.ask,
        ChannelAsk::Create { .. } | ChannelAsk::Duplicate(_) | ChannelAsk::EditThread(_)
    ) {
        let (field, placeholder) = if thread {
            (tr("TITLE"), tr("Title"))
        } else if category {
            (tr("CATEGORY NAME"), tr("New Category"))
        } else {
            (tr("CHANNEL NAME"), "new-channel")
        };
        body.extend([
            form::heading(look, field),
            typed_first(
                w,
                text_input(&w.servers_ui.channel_name, type_::ROW)
                    .key("channel-dialog/name")
                    .label(field)
                    .placeholder(placeholder, look.faint)
                    .align_y(Align::Center)
                    .color(look.text)
                    .w_full()
                    .h(40.0)
                    .px(12.0)
                    .radius(6.0)
                    .fill(look.field)
                    .on_edit(|w: &mut Window| &mut w.servers_ui.channel_name)
                    .on_submit(|w: &mut Window, _| save(w)),
            ),
        ]);
    }
    if matches!(asked.ask, ChannelAsk::Create { .. }) {
        let (label, meaning) = if category {
            (
                tr("Private Category"),
                tr(
                    "Only selected members and roles will be able to view this category. Choose them in its permissions.",
                ),
            )
        } else {
            (
                tr("Private Channel"),
                tr(
                    "Only selected members and roles will be able to view this channel. Choose them in its permissions.",
                ),
            )
        };
        body.push(form::window_switch(
            look,
            "channel-dialog/private",
            label,
            Some(meaning),
            w.servers_ui.channel_private,
            |w| w.servers_ui.channel_private ^= true,
        ));
    }
    if let Some(error) = &asked.error {
        body.push(form::error(look, error));
    }
    let buttons = vec![
        button(
            look,
            "channel-dialog/cancel",
            tr("Cancel"),
            Kind::Plain,
            Some(|w| w.dispatch(Action::Place(PlaceAction::CloseChannelDialog))),
        ),
        button(
            look,
            "channel-dialog/submit",
            &confirm,
            if deleting {
                Kind::Danger
            } else {
                Kind::Primary
            },
            ready.then_some(save),
        ),
    ];
    frame(
        w,
        "channel-dialog/",
        WIDE,
        &title,
        |w| w.dispatch(Action::Place(PlaceAction::CloseChannelDialog)),
        body,
        buttons,
    )
}

/// The room the rest of the dialog takes in the window's height.
const AROUND_KINDS: f32 = 420.0;

/// What a new channel can be, down the dialog as Discord's lists them.
fn kinds(w: &Window, community: bool, chosen: ChannelKind) -> El {
    let look = &w.look;
    let kinds = [
        (
            ChannelKind::Text,
            &icons::HASH,
            tr("Text"),
            tr("Send messages, images, GIFs, emoji, opinions, and puns"),
        ),
        (
            ChannelKind::Voice,
            &icons::VOICE,
            tr("Voice"),
            tr("Hang out together with voice, video, and screen share"),
        ),
        (
            ChannelKind::Forum,
            &icons::FORUM,
            tr("Forum"),
            tr("Create a space for organized discussions"),
        ),
        (
            ChannelKind::Announcement,
            &icons::ANNOUNCEMENT,
            tr("Announcement"),
            tr("Important updates for people in and out of the server"),
        ),
        (
            ChannelKind::Stage,
            &icons::STAGE,
            tr("Stage"),
            tr("Host events with moderated audience participation"),
        ),
    ];
    let mut list = col()
        .key("channel-dialog/kinds")
        .w_full()
        .gap(8.0)
        .max_h((w.mobile.layout().height - AROUND_KINDS).max(130.0))
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        });
    let kinds = kinds
        .into_iter()
        .filter(|(kind, ..)| community || !kind.needs_community());
    for (index, (kind, icon, name, meaning)) in kinds.enumerate() {
        let selected = kind == chosen;
        list = list.child(
            row()
                .key(format!("channel-dialog/kind/{index}"))
                .role("radio")
                .label(name)
                .focusable(true)
                .w_full()
                .px(12.0)
                .py(10.0)
                .gap(12.0)
                .items_center()
                .radius(8.0)
                .fill(if selected { look.active } else { look.raised })
                .hover(look.hover)
                .on_press(move |w: &mut Window, tx: &mut Tx| {
                    w.servers_ui.channel_kind = kind;
                    // Its name comes next, but on a phone, where the
                    // keyboard would cover the kinds.
                    if !w.compact() {
                        tx.focus("channel-dialog/name", false);
                    }
                })
                .child(icons::draw(icon, 24.0, look.secondary))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(name).font(type_::NAME).color(look.text))
                        .child(form::note(look, meaning)),
                )
                .child(icons::radio(look, selected)),
        );
    }
    list
}

/// Carries out the dialog: saves the tags picked, or the name and kind
/// typed (the core knows what to do with a deletion or an archiving).
fn save(w: &mut Window) {
    let Some(asked) = &w.client.state().channel_dialog else {
        return;
    };
    if asked.saving {
        return;
    }
    if matches!(asked.ask, ChannelAsk::EditThreadTags(_)) {
        let tags = w.areas.servers.tags.clone();
        w.dispatch(Action::Place(PlaceAction::SaveThreadTags(tags)));
        return;
    }
    let kind = w.servers_ui.channel_kind;
    let settings = ChannelSettings {
        name: w.servers_ui.channel_name.text.clone(),
        private: w.servers_ui.channel_private,
        ..Default::default()
    };
    w.dispatch(Action::Place(PlaceAction::SaveChannel { kind, settings }));
}
