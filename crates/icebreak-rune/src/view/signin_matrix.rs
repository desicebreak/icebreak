//! Matrix's sign-in, in a build with Matrix: the homeserver, Matrix ID and
//! password, the saved session offered again, and the banner over the
//! conversation until this device is verified.

use icebreak_core::{application::Action, i18n::tr};
use rune::{Align, El, TextEdit, col, row, text, text_input};

use super::kit::{Kind, button};
use crate::{
    look::{Look, type_},
    window::Window,
};

/// What the sign-in screen holds as it's filled in.
pub struct Fields {
    pub homeserver: TextEdit,
    pub username: TextEdit,
    pub password: TextEdit,
    /// A Matrix recovery key, in the verify banner.
    pub recovery: TextEdit,
    /// A saved session can be tried again.
    pub restore_available: bool,
}

impl Default for Fields {
    fn default() -> Self {
        Self {
            homeserver: TextEdit::new("https://matrix.org"),
            username: TextEdit::new(""),
            password: TextEdit::new("").secure(),
            recovery: TextEdit::new("").secure(),
            restore_available: false,
        }
    }
}

fn label(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::HEADING)
        .color(look.secondary)
}

fn input(
    look: &Look,
    edit: &TextEdit,
    key: &str,
    label: &str,
    placeholder: &str,
    find: fn(&mut Window) -> &mut TextEdit,
) -> El {
    text_input(edit, type_::BODY)
        .key(key)
        .label(label)
        .placeholder(placeholder, look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(40.0)
        .px(12.0)
        .radius(8.0)
        .fill(look.field)
        .on_edit(find)
}

/// Matrix's sign-in card.
pub fn form(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let open = !state.busy;
    let fields = &w.areas.servers.matrix;
    let mut form = col()
        .grow(1.0)
        .shrink()
        .gap(8.0)
        .child(
            text(tr("Sign in to Icebreak"))
                .font(type_::HERO)
                .color(look.text),
        )
        .child(
            text(tr("Use your existing Matrix account."))
                .font(type_::BODY)
                .color(look.secondary)
                .wrap()
                .w_full(),
        )
        .child(label(look, tr("HOMESERVER")))
        .child(input(
            look,
            &fields.homeserver,
            "signin/homeserver",
            tr("HOMESERVER"),
            "",
            |w| &mut w.areas.servers.matrix.homeserver,
        ))
        .child(label(look, tr("MATRIX ID")))
        .child(input(
            look,
            &fields.username,
            "signin/username",
            tr("MATRIX ID"),
            tr("@you:matrix.org"),
            |w| &mut w.areas.servers.matrix.username,
        ))
        .child(label(look, tr("PASSWORD")))
        .child(
            input(
                look,
                &fields.password,
                "signin/password",
                tr("PASSWORD"),
                "",
                |w| &mut w.areas.servers.matrix.password,
            )
            .on_submit(|w: &mut Window, _| login(w)),
        )
        .child(button(
            look,
            "signin/login",
            if state.busy {
                tr("Connecting...")
            } else {
                tr("Sign in")
            },
            Kind::Primary,
            open.then_some(login),
        ));
    if let Some(notice) = &state.notice {
        form = form.child(
            text(notice.clone())
                .font(type_::BODY)
                .color(look.danger)
                .wrap()
                .w_full(),
        );
    }
    if fields.restore_available && open {
        form = form.child(button(
            look,
            "signin/restore",
            tr("Retry saved session"),
            Kind::Plain,
            Some(|w: &mut Window| w.dispatch(Action::Restore)),
        ));
    }
    form.child(
        text(tr(
            "Sign in with your Matrix password. Single sign-on isn't available yet.",
        ))
        .font(type_::SMALL)
        .color(look.muted)
        .wrap()
        .w_full(),
    )
}

/// Signs in with what's typed; the password goes once it's on its way.
fn login(w: &mut Window) {
    let fields = &w.areas.servers.matrix;
    let action = Action::Login {
        homeserver: fields.homeserver.text.clone(),
        username: fields.username.text.clone(),
        password: fields.password.text.clone(),
    };
    let busy = w.client.state().busy;
    w.dispatch(action);
    if !busy && w.client.state().busy {
        w.areas.servers.matrix.password = TextEdit::new("").secure();
    }
}

/// Recovers with the key typed; the key goes once it's on its way.
fn recover(w: &mut Window) {
    let key = w.areas.servers.matrix.recovery.text.clone();
    let busy = w.client.state().busy;
    w.dispatch(Action::Recover(key));
    if !busy && w.client.state().busy {
        w.areas.servers.matrix.recovery = TextEdit::new("").secure();
    }
}

/// Above the conversation until this Matrix device is verified: a recovery
/// key verifies it, or verifying it in another client and checking again.
pub fn verify_banner(w: &Window) -> Option<El> {
    let state = w.client.state();
    if state.preview || state.trusted || !super::signin::MATRIX {
        return None;
    }
    let look = &w.look;
    let open = !state.busy;
    Some(
        row()
            .key("verify/banner")
            .w_full()
            .padding(16.0)
            .gap(14.0)
            .fill(look.raised)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(8.0)
                    .child(
                        text(tr("Verify this device to send messages"))
                            .font(type_::NAME)
                            .color(look.text),
                    )
                    .child(
                        text(tr(
                            "Use your Matrix recovery key, or verify Icebreak in another client and check again.",
                        ))
                        .font(type_::ROW)
                        .color(look.secondary)
                        .wrap()
                        .w_full(),
                    )
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .items_center()
                            .child(
                                input(
                                    look,
                                    &w.areas.servers.matrix.recovery,
                                    "verify/recovery",
                                    tr("Recovery key"),
                                    tr("Recovery key"),
                                    |w| &mut w.areas.servers.matrix.recovery,
                                )
                                .on_submit(|w: &mut Window, _| recover(w))
                                .grow(1.0),
                            )
                            .child(button(
                                look,
                                "verify/recover",
                                tr("Recover"),
                                Kind::Primary,
                                open.then_some(recover),
                            ))
                            .child(button(
                                look,
                                "verify/check",
                                tr("Check again"),
                                Kind::Plain,
                                open.then_some(|w: &mut Window| w.dispatch(Action::RefreshTrust)),
                            )),
                    ),
            ),
    )
}
