//! Manage Accounts: the dialog that lists the Discord accounts linked on
//! this device, each but the one in use with Switch, each with a menu to
//! log it out, and "Add an account", which links another beside them with
//! the sign-in screen's steps. The core keeps whether it's open and whose
//! menu is open (`AppState::manage_accounts`); the area keeps the Add
//! Account step.

use icebreak_core::{
    application::{Action, AppState},
    chat::DiscordAccount,
    i18n::tr,
};
use rune::{El, col, row, text};

use super::{
    kit::{Kind, avatar, button, small_button},
    profile_kit::{modal, panel},
    signin,
};
use crate::{look::type_, window::Window};

/// What the window keeps of the dialog: whether Add Account's step shows
/// and how many accounts were linked as it began, to tell another came.
#[derive(Default)]
pub struct Accounts {
    adding: bool,
    linked: usize,
    /// The dialog was open at the last sync.
    shown: bool,
}

impl Accounts {
    /// Add Account's step shows.
    #[cfg(test)]
    pub fn adding(&self) -> bool {
        self.adding
    }

    /// Whether the linking steps show in place of the accounts.
    fn linking(&self, state: &AppState) -> bool {
        self.adding || state.discord_link.is_some()
    }
}

fn close(w: &mut Window) {
    // Closing stops the linking, too.
    w.areas.profile.accounts.adding = false;
    w.token = rune::TextEdit::new("").secure();
    w.dispatch(Action::CloseManageAccounts);
}

fn back(w: &mut Window) {
    w.areas.profile.accounts.adding = false;
    w.token = rune::TextEdit::new("").secure();
    w.dispatch(Action::CancelDiscordLink);
}

/// Escape: the account's menu first, then Add Account's step, then the
/// dialog.
pub fn escape(w: &mut Window) -> bool {
    let state = w.client.state();
    let Some(manage) = &state.manage_accounts else {
        return false;
    };
    if manage.menu.is_some() {
        w.dispatch(Action::OpenAccountMenu(String::new()));
    } else if w.areas.profile.accounts.linking(state) {
        back(w);
    } else {
        close(w);
    }
    true
}

/// Takes in the core's dialog: Add Account's step ends once another
/// account is linked, as it goes with the dialog.
pub fn sync(w: &mut Window) -> bool {
    let state = w.client.state();
    let open = state.manage_accounts.is_some();
    let linked = state.discord_accounts.len();
    let accounts = &mut w.areas.profile.accounts;
    if open != accounts.shown {
        accounts.shown = open;
        accounts.adding = false;
        return true;
    }
    if accounts.adding && linked > accounts.linked {
        accounts.adding = false;
        w.token = rune::TextEdit::new("").secure();
        return true;
    }
    false
}

/// The dialog over the dimmed window, while the core has it open.
pub fn dialog(w: &Window) -> Option<El> {
    let look = &w.look;
    let state = w.client.state();
    let manage = state.manage_accounts.as_ref()?;
    let accounts = &w.areas.profile.accounts;
    let linking = accounts.linking(state);
    let mut parts = vec![
        text(if linking {
            "Logging in to another account will let you easily switch between accounts on this device."
        } else {
            "Switch accounts, sign in, sign out, go wild."
        })
        .font(type_::ROW)
        .color(look.secondary)
        .w_full()
        .wrap(),
    ];
    if linking {
        parts.push(signin::link_panel(w));
        parts.push(row().child(button(
            look,
            "accounts/back",
            "Back",
            Kind::Plain,
            Some(back),
        )));
    } else {
        let mut list = col().w_full().gap(8.0);
        for account in &state.discord_accounts {
            let menu = manage.menu.as_deref() == Some(account.id.as_str());
            list = list.child(card(w, account, menu));
        }
        parts.push(list);
        parts.push(button(
            look,
            "accounts/add",
            tr("Add an account"),
            Kind::Plain,
            Some(|w| {
                w.dispatch(Action::OpenAccountMenu(String::new()));
                w.areas.profile.accounts.adding = true;
                w.areas.profile.accounts.linked = w.client.state().discord_accounts.len();
            }),
        ));
    }
    Some(modal(
        "accounts",
        480.0,
        panel(
            look,
            if linking {
                "Add Account"
            } else {
                tr("Manage Accounts")
            },
            "accounts/close",
            close,
            parts,
        ),
        close,
    ))
}

/// One account: its picture and username, "Active account" under the one
/// in use, Switch on the others, and the button for its menu, which opens
/// under it.
fn card(w: &Window, account: &DiscordAccount, menu: bool) -> El {
    let look = &w.look;
    let active = account.id == w.client.state().discord_active;
    let mut names = col().grow(1.0).min_w(0.0).child(
        text(account.label())
            .font(type_::NAME)
            .color(look.text)
            .truncate(),
    );
    if active {
        names = names.child(
            text(tr("Active account"))
                .font(type_::SMALL)
                .color(rune::Color::srgb(0x43b581)),
        );
    }
    let id = account.id.clone();
    let mut line = row()
        .key(format!("accounts/card/{}", account.id))
        .w_full()
        .h(64.0)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .radius(8.0)
        .fill(look.active)
        .child(avatar(
            w,
            account.avatar.as_deref(),
            account.label(),
            40.0,
            None,
            look.active,
        ))
        .child(names);
    if !active {
        let id = account.id.clone();
        line = line.child(small_button(
            look,
            format!("accounts/switch/{}", account.id),
            "Switch",
            Kind::Plain,
            move |w| w.dispatch(Action::SwitchDiscordAccount(id.clone())),
        ));
    }
    line = line.child(small_button(
        look,
        format!("accounts/more/{}", account.id),
        "…",
        Kind::Plain,
        move |w| w.dispatch(Action::OpenAccountMenu(id.clone())),
    ));
    if !menu {
        return line;
    }
    let id = account.id.clone();
    col().w_full().gap(4.0).child(line).child(
        row().w_full().justify_end().child(
            row()
                .key(format!("accounts/logout/{}", account.id))
                .role("button")
                .label("Log out")
                .focusable(true)
                .w(200.0)
                .h(36.0)
                .px(12.0)
                .items_center()
                .radius(6.0)
                .fill(look.raised)
                .hover(look.hover)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::LogOutDiscordAccount(id.clone()));
                })
                .child(text("Log out").font(type_::ROW).color(look.danger)),
        ),
    )
}
