//! Create a Server, titled Customize Your Server as Discord's last step is:
//! the icon with Upload and Remove, the name's field and Create.

use crate::area::servers::WindowAreaServers;
use crate::servers::WindowServers;
use icebreak_app_state::{Action, CreateServerDialog, PlaceAction};
use icebreak_text::i18n::tr;
use rune::{Align, El, SurfaceFit, el, row, text_input};

use super::{NARROW, frame};
use icebreak_rune_kit::{
    form,
    look::type_,
    pictures::image_fit,
    pump::DialogIcon,
    widgets::{Kind, button, server_corner, server_letters, small_button, typed_first},
    window::Window,
};

pub fn create_modal(w: &Window, dialog: &CreateServerDialog) -> El {
    let look = &w.look;
    let busy = dialog.creating || dialog.reading_icon;
    let icon = dialog
        .icon
        .as_ref()
        .and_then(|picked| image_fit(&picked.preview, SurfaceFit::Fill))
        .map(|picture| picture.size(72.0, 72.0).radius(server_corner(72.0)))
        .unwrap_or_else(|| server_letters(look, &dialog.name, 72.0));
    let mut icon_actions = row().gap(8.0).items_center();
    icon_actions = icon_actions.child(small_button(
        look,
        "server/create-icon",
        tr("Upload Icon"),
        Kind::Plain,
        move |w| {
            if !busy {
                w.pick_dialog_icon(DialogIcon::NewServer);
            }
        },
    ));
    if dialog.icon.is_some() {
        icon_actions = icon_actions.child(small_button(
            look,
            "server/create-icon-remove",
            tr("Remove"),
            Kind::Danger,
            move |w| {
                if !busy {
                    w.dispatch(Action::Place(PlaceAction::CreateServerIcon(None)));
                }
            },
        ));
    }
    let can_create = !busy && dialog.name.trim().chars().count() >= 2;
    let mut body = vec![
        form::note(
            look,
            tr(
                "Give your new server a personality with a name and an icon. You can always change it later.",
            ),
        ),
        row()
            .w_full()
            .gap(14.0)
            .items_center()
            .child(el().size(72.0, 72.0).child(icon))
            .child(icon_actions),
        form::heading(look, tr("SERVER NAME")),
        typed_first(
            w,
            text_input(&w.servers_ui.create_name, type_::ROW)
                .key("server/create-name")
                .label(tr("SERVER NAME"))
                .placeholder(tr("Server name"), look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .w_full()
                .h(40.0)
                .px(12.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(|w: &mut Window| &mut w.servers_ui.create_name)
                .on_submit(|w: &mut Window, _| create(w)),
        ),
    ];
    if dialog.reading_icon {
        body.push(form::note(look, tr("Reading picture...")));
    } else if dialog.creating {
        body.push(form::note(look, tr("Creating server...")));
    }
    if let Some(error) = &dialog.error {
        body.push(form::error(look, error));
    }
    let buttons = vec![
        button(
            look,
            "server/switch-join",
            tr("Join a Server"),
            Kind::Plain,
            (!busy)
                .then_some(|w: &mut Window| w.dispatch(Action::Place(PlaceAction::OpenJoinServer))),
        ),
        button(
            look,
            "server/create-cancel",
            tr("Cancel"),
            Kind::Plain,
            (!dialog.creating).then_some(|w: &mut Window| {
                w.dispatch(Action::Place(PlaceAction::CloseCreateServer));
            }),
        ),
        button(
            look,
            "server/create-submit",
            if dialog.creating {
                tr("Creating...")
            } else {
                tr("Create")
            },
            Kind::Primary,
            can_create.then_some(create),
        ),
    ];
    frame(
        w,
        "server/create-",
        NARROW,
        tr("Customize Your Server"),
        |w| w.dispatch(Action::Place(PlaceAction::CloseCreateServer)),
        body,
        buttons,
    )
}

/// Sends the typed name, then creates the server, once it has two letters.
fn create(w: &mut Window) {
    w.sync_servers();
    let ready = w
        .client
        .state()
        .create_server
        .as_ref()
        .is_some_and(|d| !d.creating && !d.reading_icon && d.name.trim().chars().count() >= 2);
    if ready {
        w.dispatch(Action::Place(PlaceAction::CreateServer));
    }
}
