//! Join a Server, or the dialog a clicked invite link opens: the field
//! (Join's alone), the server once found, how joining goes, and its
//! buttons.

use icebreak_app_state::{Action, JoinDialog, PlaceAction};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, col, row, text, text_input};

use super::{NARROW, frame};
use icebreak_rune_kit::{
    form,
    look::type_,
    widgets::{Kind, button, server_icon, typed_first},
    window::Window,
};

pub fn join_modal(w: &Window, dialog: &JoinDialog) -> El {
    let look = &w.look;
    let preview = dialog.preview.as_ref();
    let busy = dialog.resolving || dialog.joining;
    let title = if dialog.from_link {
        tr("You've been invited to join a server")
    } else {
        tr("Join a Server")
    };
    let mut body = Vec::new();
    if !dialog.from_link {
        body.extend([
            form::note(
                look,
                tr("Paste an invite link or code to join a server you were invited to."),
            ),
            form::heading(look, tr("Invite link")),
            typed_first(
                w,
                text_input(&w.servers_ui.join_input, type_::ROW)
                    .key("server/join-input")
                    .label(tr("Invite link"))
                    .placeholder("https://discord.gg/icebreak", look.faint)
                    .align_y(Align::Center)
                    .color(look.text)
                    .w_full()
                    .h(40.0)
                    .px(12.0)
                    .radius(6.0)
                    .fill(look.field)
                    .on_edit(|w: &mut Window| &mut w.servers_ui.join_input)
                    .on_submit(|w: &mut Window, _| find(w)),
            ),
        ]);
    }
    if let Some(preview) = preview {
        let detail = match (preview.members, preview.online) {
            (Some(members), Some(online)) if members >= 5 || online > 0 => {
                i18n::fill(tr("{0} online, {1} members"), &[&online, &members])
            }
            _ if preview.voice => preview.channel.clone(),
            _ => format!("#{}", preview.channel),
        };
        let face = server_icon(w, preview.icon.as_deref(), &preview.name, 48.0);
        body.push(
            row()
                .key("server/join-preview")
                .w_full()
                .padding(12.0)
                .gap(12.0)
                .items_center()
                .radius(8.0)
                .fill(look.raised)
                .child(face)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(preview.name.clone())
                                .font(type_::TITLE)
                                .color(look.text)
                                .truncate(),
                        )
                        .child(
                            text(detail)
                                .font(type_::SMALL)
                                .color(look.secondary)
                                .truncate(),
                        ),
                ),
        );
    }
    let status = if dialog.captcha.is_some() && w.around.desktop().shows_pages() {
        tr("Discord asks for a captcha first.")
    } else if dialog.captcha.is_some() {
        tr("Discord asks for a captcha first. Solve it in your browser.")
    } else if dialog.joining {
        tr("Joining...")
    } else if dialog.resolving {
        tr("Looking up the invite...")
    } else if dialog.member {
        tr("You're already in this server.")
    } else {
        ""
    };
    if !status.is_empty() {
        body.push(form::note(look, status));
    }
    if let Some(error) = &dialog.error {
        body.push(form::error(look, error));
    }
    let confirm = if dialog.member {
        tr("Open Server")
    } else if preview.is_some() {
        tr("Join in Browser")
    } else if dialog.from_link {
        ""
    } else {
        tr("Find Invite")
    };
    let state = w.client.state();
    let mut buttons = vec![button(
        look,
        "server/join-cancel",
        if confirm.is_empty() {
            tr("Close")
        } else {
            tr("Cancel")
        },
        Kind::Plain,
        Some(|w| w.dispatch(Action::Place(PlaceAction::CloseJoin))),
    )];
    if dialog.captcha.is_some() {
        buttons.push(button(
            look,
            "server/join-captcha",
            tr("Open the captcha again"),
            Kind::Plain,
            Some(|w| w.dispatch(Action::Place(PlaceAction::OpenJoinCaptcha))),
        ));
    }
    if !dialog.from_link && state.discord().online && !state.preview {
        buttons.push(button(
            look,
            "server/switch-create",
            tr("Create a Server"),
            Kind::Plain,
            (!busy).then_some(|w: &mut Window| {
                w.dispatch(Action::Place(PlaceAction::OpenCreateServer));
            }),
        ));
    }
    if !confirm.is_empty() {
        buttons.push(button(
            look,
            "server/join-submit",
            confirm,
            Kind::Primary,
            (!busy).then_some(|w: &mut Window| {
                if w.client
                    .state()
                    .join
                    .as_ref()
                    .is_some_and(|join| join.preview.is_some())
                {
                    w.dispatch(Action::Place(PlaceAction::JoinServer));
                } else {
                    find(w);
                }
            }),
        ));
    }
    frame(
        w,
        "server/join-",
        NARROW,
        title,
        |w| w.dispatch(Action::Place(PlaceAction::CloseJoin)),
        body,
        buttons,
    )
}

/// Looks the typed invite up, unless one is being looked up or joined.
fn find(w: &mut Window) {
    let busy = w
        .client
        .state()
        .join
        .as_ref()
        .is_none_or(|join| join.resolving || join.joining);
    if !busy {
        let code = w.servers_ui.join_input.text.trim().to_owned();
        w.dispatch(Action::Place(PlaceAction::FindInvite(code)));
    }
}
