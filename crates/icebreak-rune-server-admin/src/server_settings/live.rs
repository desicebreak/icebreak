//! What Server Settings does as time passes: Members searches once the
//! typing stops, each page starts at its top, Invites counts down each second, and a wide Roles opens a
//! role and its members beside the list.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{Action, MemberInput, RoleInput, SettingsAction, SettingsPage};
use icebreak_rune_kit::window::Window;
use icebreak_text::clock;
use rune::{Tx, WakeKey};

use super::roles::Spread;

/// How long the typing rests before Members searches, as in Discord's
/// client.
const SETTLE: f64 = 0.3;
const SEARCH: WakeKey = WakeKey::new(0x006d_656d_6265_7273);
const COUNTDOWN: WakeKey = WakeKey::new(0x0069_6e76_6974_6573);

/// True when what the page shows changed.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    to_top(w, tx);
    enum Shown {
        Members,
        Roles,
        /// Whether any invite counts down.
        Invites(bool),
    }
    let shown = match w
        .client
        .state()
        .server_settings
        .as_ref()
        .and_then(|core| core.page.as_ref())
    {
        Some(SettingsPage::Members(_)) => Shown::Members,
        Some(SettingsPage::Roles(_)) => Shown::Roles,
        Some(SettingsPage::Invites(page)) => {
            Shown::Invites(page.invites.iter().any(|invite| invite.expires.is_some()))
        }
        _ => return false,
    };
    match shown {
        Shown::Members => search(w, tx),
        Shown::Roles => beside(w),
        Shown::Invites(false) => false,
        Shown::Invites(true) => {
            let now = clock::now_ms();
            let next = 1000 - now % 1000;
            tx.wake_after_key(COUNTDOWN, std::time::Duration::from_millis(next));
            let second = now / 1000;
            std::mem::replace(&mut w.server_settings_ui.second, second) != second
        }
    }
}

/// Another page, or a new search of Members, starts at its top, wherever the
/// last was scrolled to.
fn to_top(w: &mut Window, tx: &mut Tx) {
    let shown = w.client.state().server_settings.as_ref().map(|core| {
        let searching = matches!(&core.page, Some(SettingsPage::Members(page))
            if page.members.is_empty());
        (core.section, searching)
    });
    let was = std::mem::replace(&mut w.server_settings_ui.shown, shown);
    if let (Some((was, _)), Some((now, searching))) = (was, shown)
        && (was != now || searching)
    {
        tx.scroll_to_instant("server-settings/body", 0.0, 0.0);
    }
}

fn search(w: &mut Window, tx: &mut Tx) -> bool {
    let typed = w.server_settings_ui.member_search.edit.text.clone();
    let settled = super::people::page(w).is_none_or(|page| page.text == typed.trim());
    let ui = &mut w.server_settings_ui;
    if settled {
        ui.searching = None;
        return false;
    }
    let now = tx.clock();
    let since = match &ui.searching {
        Some((text, since)) if *text == typed => *since,
        _ => {
            ui.searching = Some((typed.clone(), now));
            now
        }
    };
    let left = SETTLE - (now - since);
    if left > 0.0 {
        tx.wake_after_key(SEARCH, std::time::Duration::from_secs_f64(left));
        return false;
    }
    ui.searching = None;
    w.dispatch(Action::Settings(SettingsAction::Members(
        MemberInput::Search(typed),
    )));
    true
}

/// Where the list and the open role are side by side, a role is always
/// open, and where its members have a column, they're fetched with it.
fn beside(w: &mut Window) -> bool {
    let spread = Spread::of(w);
    if spread == Spread::One {
        return false;
    }
    let Some(core) = w.client.state().server_settings.as_ref() else {
        return false;
    };
    let Some(SettingsPage::Roles(page)) = &core.page else {
        return false;
    };
    let action = match &page.open {
        None => {
            let rules = w.client.app.role_rules(&core.server);
            page.listed()
                .into_iter()
                .find(|role| rules.lock(&role.id, role.position).is_none())
                .or_else(|| page.listed().first().copied())
                .or_else(|| page.everyone())
                .map(|role| RoleInput::Open(Some(role.id.clone())))
        }
        Some(draft)
            if spread == Spread::Columns
                && draft.members.is_none()
                && !page.is_everyone(&draft.id)
                && w.server_settings_ui.role_asked.as_ref() != Some(&draft.id) =>
        {
            w.server_settings_ui.role_asked = Some(draft.id.clone());
            Some(RoleInput::LoadMembers)
        }
        Some(draft) => {
            // Opened again later, its members are asked for again.
            if w.server_settings_ui.role_asked.as_ref() != Some(&draft.id) {
                w.server_settings_ui.role_asked = None;
            }
            None
        }
    };
    let Some(action) = action else {
        return false;
    };
    w.dispatch(Action::Settings(SettingsAction::Roles(action)));
    true
}
