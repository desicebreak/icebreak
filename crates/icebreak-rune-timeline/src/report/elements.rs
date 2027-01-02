//! What a page of the report menu holds, element by element.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, MenuChoice, PersonAsk, PlaceAction, ReportAction, ReportDialog, ReportFlow,
    ReportSending, SettingsAction,
};
use icebreak_model::{
    chat::Muting,
    report::{ReportElement, ReportElementKind, ReportOption},
};
use icebreak_rune_kit::{
    icons,
    look::type_,
    widgets::{Kind, button_with, server_icon},
    window::Window,
};
use icebreak_text::i18n::{self, tr};
use rune::{El, col, el, row, text, text_input};

use super::{close, send};

fn words(words: &str, font: rune::TextStyle, ink: rune::Color) -> El {
    text(words.to_owned())
        .label(words)
        .font(font)
        .color(ink)
        .wrap()
        .w_full()
}

/// Draws `element`, the page's `index`th; nothing for one that has nothing
/// to show now.
pub(super) fn view(
    w: &Window,
    dialog: &ReportDialog,
    flow: &ReportFlow,
    index: usize,
    element: &ReportElement,
) -> Option<El> {
    let look = &w.look;
    let name = element.name.as_str();
    Some(match &element.kind {
        ReportElementKind::Checkbox(options) => {
            let mut list = col().w_full().gap(4.0);
            for option in options {
                list = list.child(checkbox(w, flow, name, option));
            }
            list
        }
        ReportElementKind::Dropdown { title, options } => dropdown(w, flow, name, title, options),
        ReportElementKind::FreeText {
            title,
            subtitle,
            placeholder,
            rows,
            limit,
        } => {
            let page = flow.at();
            let edit = w.areas.messages.report.text(page, name)?;
            let field = name.to_owned();
            let label = title.as_deref().unwrap_or_else(|| tr("Details"));
            let mut block = col().w_full().gap(4.0);
            if let Some(title) = title {
                block = block.child(words(title, type_::NAME, look.text));
            }
            if let Some(subtitle) = subtitle {
                block = block.child(words(subtitle, type_::SMALL, look.muted));
            }
            block
                .child(
                    text_input(edit, type_::ROW)
                        .key(format!("report/text/{name}"))
                        .label(label)
                        .placeholder(placeholder.clone().unwrap_or_default(), look.faint)
                        .color(look.text)
                        .w_full()
                        .min_h(*rows as f32 * 20.0 + 16.0)
                        .padding(8.0)
                        .radius(6.0)
                        .fill(look.field)
                        .return_inserts_newline(true)
                        .on_edit(move |w: &mut Window| {
                            w.areas.messages.report.field(page, &field, "")
                        }),
                )
                .child(
                    text(format!("{}/{limit}", edit.text.chars().count()))
                        .font(type_::SMALL)
                        .color(look.muted),
                )
        }
        ReportElementKind::Text { header, body } => col()
            .w_full()
            .gap(4.0)
            .child(words(header, type_::NAME, look.text))
            .child(words(body, type_::ROW, look.secondary)),
        ReportElementKind::ExternalLink {
            url,
            text: link,
            description,
        } => {
            let target = url.clone();
            let mut block = col().w_full().gap(2.0).child(
                row()
                    .key(format!("report/link/{index}"))
                    .role("link")
                    .label(link)
                    .focusable(true)
                    .gap(6.0)
                    .items_center()
                    .child(text(link.clone()).font(type_::ROW).color(look.accent))
                    .child(icons::draw(&icons::LINK, 14.0, look.accent))
                    .on_press(move |w: &mut Window| w.client.queue_open_url(target.clone())),
            );
            if let Some(description) = description {
                block = block.child(words(description, type_::SMALL, look.muted));
            }
            block
        }
        ReportElementKind::TextLine {
            title,
            body,
            sms,
            sms_body,
        } => {
            let how = match sms_body {
                Some(word) => i18n::fill(tr("Text {} to {}"), &[word, sms]),
                None => i18n::fill(tr("Text {}"), &[sms]),
            };
            col()
                .w_full()
                .gap(4.0)
                .child(words(title, type_::NAME, look.text))
                .child(words(body, type_::ROW, look.secondary))
                .child(words(&how, type_::ROW, look.text))
        }
        ReportElementKind::Breadcrumbs => {
            let mut trail = row().w_full().gap(4.0).items_center().flex_wrap();
            for (at, step) in flow.breadcrumbs().iter().enumerate() {
                if at > 0 {
                    trail = trail.child(icons::draw(&icons::CHEVRON_RIGHT, 12.0, look.muted));
                }
                trail = trail.child(text(step.clone()).font(type_::SMALL).color(look.muted));
            }
            trail
        }
        // The server's icon and name, or the message.
        ReportElementKind::GuildPreview | ReportElementKind::MessagePreview
            if dialog.about_server() =>
        {
            let icon = icon_of(w, &dialog.room);
            row()
                .key("report/preview")
                .w_full()
                .padding(12.0)
                .gap(12.0)
                .items_center()
                .radius(8.0)
                .fill(look.field)
                .child(server_icon(w, icon, &dialog.author, 40.0))
                .child(words(&dialog.author, type_::NAME, look.text).grow(1.0))
        }
        ReportElementKind::GuildPreview => return None,
        ReportElementKind::MessagePreview => col()
            .key("report/preview")
            .w_full()
            .padding(12.0)
            .gap(4.0)
            .radius(8.0)
            .fill(look.field)
            .child(words(&dialog.author, type_::NAME, look.text))
            .child(words(&dialog.excerpt, type_::ROW, look.secondary)),
        ReportElementKind::Success => {
            row()
                .w_full()
                .justify_center()
                .child(icons::draw(&icons::CHECK, 48.0, look.accent))
        }
        ReportElementKind::Fail => {
            row()
                .w_full()
                .justify_center()
                .child(icons::draw(&icons::X, 48.0, look.danger))
        }
        // What may be done next, once the report is in.
        ReportElementKind::BlockUsers
        | ReportElementKind::MuteUsers
        | ReportElementKind::LeaveGuild
        | ReportElementKind::DeleteMessage => {
            if flow.sending != ReportSending::Sent {
                return None;
            }
            after(w, dialog, &element.kind)?
        }
    })
}

fn checkbox(w: &Window, flow: &ReportFlow, name: &str, option: &ReportOption) -> El {
    let look = &w.look;
    let ticked = flow.answer(name).contains(&option.value);
    let (element, value) = (name.to_owned(), option.value.clone());
    let mut said = col()
        .grow(1.0)
        .min_w(0.0)
        .child(words(&option.label, type_::ROW, look.text));
    if let Some(description) = &option.description {
        said = said.child(words(description, type_::SMALL, look.muted));
    }
    row()
        .key(format!("report/check/{name}/{}", option.value))
        .role("checkbox")
        .label(&option.label)
        .focusable(true)
        .w_full()
        .min_h(36.0)
        .px(8.0)
        .gap(10.0)
        .items_center()
        .radius(8.0)
        .hover(look.hover)
        .child(icons::checkbox(look, ticked))
        .child(said)
        .on_press(move |w: &mut Window| {
            send(
                w,
                ReportAction::Toggle {
                    element: element.clone(),
                    value: value.clone(),
                },
            );
        })
}

/// The chosen option, opening the list of them under it.
fn dropdown(
    w: &Window,
    flow: &ReportFlow,
    name: &str,
    title: &str,
    options: &[ReportOption],
) -> El {
    let look = &w.look;
    let answer = flow.answer(name).first();
    let chosen = options
        .iter()
        .find(|option| Some(&option.value) == answer)
        .map_or_else(|| tr("Select…"), |option| option.label.as_str());
    let open = w.areas.messages.report.open.as_deref() == Some(name);
    let mut block = col().w_full().gap(4.0);
    if !title.is_empty() {
        block = block.child(words(title, type_::NAME, look.text));
    }
    let element = name.to_owned();
    block = block.child(
        row()
            .key(format!("report/select/{name}"))
            .role("button")
            .label(chosen)
            .focusable(true)
            .w_full()
            .h(40.0)
            .px(12.0)
            .items_center()
            .radius(6.0)
            .fill(look.field)
            .child(
                text(chosen.to_owned())
                    .font(type_::ROW)
                    .color(look.text)
                    .truncate()
                    .grow(1.0),
            )
            .child(icons::draw(&icons::CHEVRON_DOWN, 16.0, look.secondary))
            .on_press(move |w: &mut Window| {
                let shown = &mut w.areas.messages.report.open;
                *shown = (shown.as_ref() != Some(&element)).then(|| element.clone());
            }),
    );
    if !open {
        return block;
    }
    for option in options {
        let (element, value) = (name.to_owned(), option.value.clone());
        block = block.child(
            row()
                .key(format!("report/option/{name}/{}", option.value))
                .role("menuitem")
                .label(&option.label)
                .focusable(true)
                .w_full()
                .h(32.0)
                .px(12.0)
                .items_center()
                .radius(4.0)
                .hover(look.hover)
                .child(text(option.label.clone()).font(type_::ROW).color(look.text))
                .on_press(move |w: &mut Window| {
                    w.areas.messages.report.open = None;
                    send(
                        w,
                        ReportAction::Set {
                            element: element.clone(),
                            value: value.clone(),
                        },
                    );
                }),
        );
    }
    block
}

/// The address of a listed server's icon.
fn icon_of<'a>(w: &'a Window, server: &str) -> Option<&'a str> {
    let mut servers = w.client.state().servers.iter();
    servers.find(|known| known.id == server)?.icon.as_deref()
}

/// Block or mute the author, delete the message or leave the server, as
/// Icebreak does each elsewhere; none when it can't be done here.
fn after(w: &Window, dialog: &ReportDialog, kind: &ReportElementKind) -> Option<El> {
    let look = &w.look;
    let state = w.client.state();
    let button = |key: &str, label: &str, enabled: bool, press: Box<dyn Fn(&mut Window)>| {
        row()
            .w_full()
            .child(button_with(look, key, label, Kind::Plain, enabled, move |w| press(w)).grow(1.0))
    };
    Some(match kind {
        ReportElementKind::BlockUsers => {
            let user = dialog.user.clone()?;
            let label = i18n::fill(tr("Block {}"), &[&dialog.author]);
            button(
                "report/block",
                &label,
                true,
                Box::new(move |w| {
                    close(w);
                    w.dispatch(Action::Settings(SettingsAction::AskPerson {
                        user: user.clone(),
                        ask: PersonAsk::Block,
                        location: "ContextMenu",
                    }));
                }),
            )
        }
        ReportElementKind::MuteUsers => {
            let dm = state.dm_with(dialog.user.as_deref()?)?;
            let (room, muted) = (dm.id.clone(), dm.muted);
            let label = if muted {
                i18n::fill(tr("{} is muted"), &[&dialog.author])
            } else {
                i18n::fill(tr("Mute {}"), &[&dialog.author])
            };
            button(
                "report/mute",
                &label,
                !muted,
                Box::new(move |w| {
                    w.dispatch(Action::Place(PlaceAction::MuteDm {
                        room: room.clone(),
                        muting: Muting::Always,
                    }));
                }),
            )
        }
        ReportElementKind::DeleteMessage => {
            state
                .message(&dialog.item)
                .filter(|message| message.can_delete)?;
            let item = dialog.item.clone();
            button(
                "report/delete",
                tr("Delete Message"),
                true,
                Box::new(move |w| {
                    close(w);
                    w.dispatch(Action::RequestDelete(item.clone()));
                }),
            )
        }
        ReportElementKind::LeaveGuild => {
            if !dialog.about_server()
                || !w
                    .client
                    .app
                    .menu_choices(&dialog.room)
                    .contains(&MenuChoice::LeaveServer)
            {
                return None;
            }
            let server = dialog.room.clone();
            button(
                "report/leave",
                tr("Leave Server"),
                true,
                Box::new(move |w| {
                    close(w);
                    w.dispatch(Action::Place(PlaceAction::AskLeaveServer(server.clone())));
                }),
            )
        }
        _ => el(),
    })
}
