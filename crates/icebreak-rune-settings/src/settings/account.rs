//! My Account: this account's card with its profile and status, reconnect
//! and sign out; and Discord's "Change your username" dialog over Settings.

use icebreak_app_state::{Action, PlaceAction, SettingsAction};
use icebreak_text::i18n::tr;
use rune::{El, TextEdit, col, row, text};

pub use icebreak_rune_kit::ui::settings::UsernameDraft;
use icebreak_rune_kit::{
    form,
    look::type_,
    profile_kit::{modal, panel, section, setting},
    widgets::{Kind, avatar, small_button},
    window::Window,
};
use icebreak_rune_people::status::dot;

/// The username dialog closes once Discord took the name it sent.
pub fn sync(w: &mut Window) -> bool {
    let state = w.client.state();
    if let Some(draft) = &w.areas.profile.username
        && draft.submitted
        && !state.username_saving
        && state.username_error.is_none()
    {
        w.areas.profile.username = None;
        return true;
    }
    false
}

fn edit_username(w: &mut Window) {
    let current = w
        .client
        .state()
        .discord()
        .username
        .clone()
        .unwrap_or_default();
    w.areas.profile.username_text = TextEdit::new(current);
    w.areas.profile.password_text = TextEdit::new("").secure();
    w.areas.profile.username = Some(UsernameDraft { submitted: false });
    w.dispatch(Action::Place(PlaceAction::ClearUsernameError));
}

/// It stays open while Discord answers, as Discord's does.
fn cancel_username(w: &mut Window) {
    if w.client.state().username_saving {
        return;
    }
    w.areas.profile.username = None;
    w.dispatch(Action::Place(PlaceAction::ClearUsernameError));
}

/// Escape closes the username dialog.
pub fn escape(w: &mut Window) -> bool {
    if w.areas.profile.username.is_some() {
        cancel_username(w);
        true
    } else {
        false
    }
}

fn save_username(w: &mut Window) {
    let ui = &mut w.areas.profile;
    let Some(draft) = &mut ui.username else {
        return;
    };
    if ui.username_text.text.trim().is_empty() || ui.password_text.text.is_empty() {
        return;
    }
    draft.submitted = true;
    let action = Action::Place(PlaceAction::ChangeUsername {
        username: ui.username_text.text.clone(),
        password: ui.password_text.text.clone(),
    });
    w.dispatch(action);
}

/// Discord's "Change your username" dialog over Settings, while its Edit
/// is open: the new username, the current password, and Done.
pub fn username_dialog(w: &Window) -> Option<El> {
    let look = &w.look;
    let _draft = w.areas.profile.username.as_ref()?;
    let ui = &w.areas.profile;
    let state = w.client.state();
    let saving = state.username_saving;
    let ready =
        !saving && !ui.username_text.text.trim().is_empty() && !ui.password_text.text.is_empty();
    let mut parts = vec![
        form::note(look, tr("Enter a new username and your existing password.")),
        col()
            .w_full()
            .gap(8.0)
            .child(form::heading(look, tr("Username")))
            .child(
                form::field(
                    look,
                    &ui.username_text,
                    "account/username",
                    tr("Username"),
                    "",
                    |w| &mut w.areas.profile.username_text,
                )
                .on_submit(|w: &mut Window, _| save_username(w)),
            )
            .child(form::note(
                look,
                tr("Please only use numbers, letters, underscores _ , or periods."),
            )),
        col()
            .w_full()
            .gap(8.0)
            .child(form::heading(look, tr("Current password")))
            .child(
                form::field(
                    look,
                    &ui.password_text,
                    "account/password",
                    tr("Current password"),
                    "",
                    |w| &mut w.areas.profile.password_text,
                )
                .on_submit(|w: &mut Window, _| save_username(w)),
            ),
    ];
    if let Some(error) = &state.username_error {
        parts.push(form::error(look, error));
    }
    parts.push(
        row()
            .w_full()
            .gap(8.0)
            .justify_end()
            .child(small_button(
                look,
                "account/username-cancel",
                tr("Cancel"),
                Kind::Plain,
                cancel_username,
            ))
            .child(small_button(
                look,
                "account/username-done",
                if saving { tr("Saving...") } else { tr("Done") },
                Kind::Primary,
                move |w| {
                    if ready {
                        save_username(w);
                    }
                },
            )),
    );
    Some(modal(
        w,
        "account/username-dialog",
        440.0,
        panel(
            look,
            tr("Change your username"),
            "account/username-close",
            cancel_username,
            parts,
        ),
        cancel_username,
    ))
}

pub(super) fn page(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let linked = state.discord().linked || state.servers.iter().any(|server| server.discord);
    let name = state
        .discord()
        .name
        .clone()
        .or_else(|| state.primary().signed_in.clone())
        .unwrap_or_else(|| tr("Preview").to_owned());
    let detail = state.primary().signed_in.as_deref().unwrap_or("");
    let hidden = w.prefs.streamer.active(state.voice.sharing.is_some());
    let mut identity = row()
        .w_full()
        .gap(16.0)
        .items_center()
        .child(avatar(
            w,
            state.discord().avatar.as_deref(),
            &name,
            64.0,
            Some(dot(state.discord().presence, state.preview)),
            look.raised,
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(name).font(type_::TITLE).color(look.text).truncate())
                .child(text(detail).font(type_::SMALL).color(look.muted).truncate()),
        );
    if linked {
        identity = identity.child(small_button(
            look,
            "settings/edit-profile",
            tr("Edit profile"),
            Kind::Plain,
            |w| {
                w.settings.open = false;
                w.dispatch(Action::Place(PlaceAction::EditProfile));
            },
        ));
    }
    let mut account = vec![identity];
    if linked && !state.preview {
        account.push(setting(
            look,
            tr("Username"),
            Some(if hidden {
                tr("Hidden by streamer mode")
            } else {
                state.discord().username.as_deref().unwrap_or(tr("Not set"))
            }),
            Some(small_button(
                look,
                "account/username-edit",
                tr("Edit"),
                Kind::Plain,
                edit_username,
            )),
        ));
    }
    if linked {
        account.push(setting(
            look,
            tr("Custom status"),
            Some(tr("The line and emoji under your name.")),
            Some(small_button(
                look,
                "account/custom-status-edit",
                if state.discord().custom_status.is_some() {
                    tr("Change custom status")
                } else {
                    tr("Set a custom status")
                },
                Kind::Plain,
                |w| {
                    w.settings.open = false;
                    w.dispatch(Action::Settings(SettingsAction::OpenStatusEditor));
                },
            )),
        ));
    }
    let mut device = Vec::new();
    if let Some(storage) = state.primary().storage {
        device.push(setting(
            look,
            tr("Where your login is kept"),
            Some(tr(storage)),
            None,
        ));
    }
    if !state.preview && !state.online {
        let busy = state.busy;
        device.push(setting(
            look,
            tr("Icebreak is offline"),
            Some(tr("Reconnect asks Discord to try again now.")),
            Some(small_button(
                look,
                "settings/reconnect",
                tr("Reconnect"),
                Kind::Plain,
                move |w| {
                    if !busy {
                        w.dispatch(Action::RetrySync);
                    }
                },
            )),
        ));
    }
    device.push(if state.preview {
        setting(
            look,
            tr("You're in the preview"),
            None,
            Some(small_button(
                look,
                "settings/signout",
                tr("Back to sign in"),
                Kind::Plain,
                sign_out,
            )),
        )
    } else {
        let busy = state.busy || state.sending.is_some();
        setting(
            look,
            tr("Sign out of Icebreak"),
            Some(tr("Leave this account on this device.")),
            Some(small_button(
                look,
                "settings/signout",
                tr("Sign out"),
                Kind::Danger,
                move |w| {
                    if !busy {
                        sign_out(w);
                    }
                },
            )),
        )
    });
    col()
        .w_full()
        .gap(16.0)
        .child(section(look, tr("Account"), account))
        .child(section(look, tr("This device"), device))
}

fn sign_out(w: &mut Window) {
    w.settings.open = false;
    w.dispatch(Action::Logout);
}
