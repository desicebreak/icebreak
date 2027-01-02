//! Who made the ban whose details show and when, which the audit log alone
//! tells: asked for once a ban has been shown for a moment, so going from
//! one to the next asks for none of those between.

use std::time::Duration;

use icebreak_app_account::prelude::*;
use icebreak_app_state::{
    Action, BanInput, BansPage, ServerSettings, SettingsAction, SettingsPage,
};
use icebreak_model::chat::Permission;
use icebreak_rune_kit::{look::type_, times, window::Window};
use icebreak_text::i18n::{self, tr};
use rune::{El, Tx, WakeKey, el, text};

use super::panes;

const SETTLE: Duration = Duration::from_millis(350);
const WAKE: WakeKey = WakeKey::new(0x6261_6e5f_7472_6163);

/// The ban to ask about: the one in the dialog, or whose details are beside
/// the list, unless it was asked about or this account can't see the log.
fn wanted(w: &Window) -> Option<&str> {
    let core = w.client.state().server_settings.as_ref()?;
    let SettingsPage::Bans(page) = core.page.as_ref()? else {
        return None;
    };
    let shown = match page.open_ban() {
        None if panes::beside(w) => page.chosen_ban(),
        open => open,
    };
    let user = shown?.user.id.as_str();
    (!page.records.contains_key(user) && traceable(w, core)).then_some(user)
}

fn traceable(w: &Window, core: &ServerSettings) -> bool {
    w.client.app.may(&core.server, Permission::ViewAuditLog)
}

/// Asks about the ban shown once it has been for [`SETTLE`].
pub fn follow(w: &mut Window, tx: &mut Tx) {
    let now = tx.clock();
    let Some(user) = wanted(w) else {
        if w.server_settings_ui.ban_settling.take().is_some() {
            tx.cancel_wake(WAKE);
        }
        return;
    };
    match &w.server_settings_ui.ban_settling {
        Some((known, due)) if known == user => {
            if now < *due {
                tx.wake_after_key(WAKE, Duration::from_secs_f64(due - now));
                return;
            }
            let user = user.to_owned();
            w.server_settings_ui.ban_settling = None;
            w.dispatch(Action::Settings(SettingsAction::Bans(BanInput::Trace(
                user,
            ))));
        }
        _ => {
            let user = user.to_owned();
            w.server_settings_ui.ban_settling = Some((user, now + SETTLE.as_secs_f64()));
            tx.wake_after_key(WAKE, SETTLE);
        }
    }
}

/// Banned by and Banned on, where the audit log said.
pub fn facts(w: &Window, page: &BansPage, user: &str) -> Vec<El> {
    let Some(record) = page.record(user) else {
        return Vec::new();
    };
    let by = record
        .by
        .as_deref()
        .map(|by| panes::fact(&w.look, tr("Banned by"), by));
    let on = panes::fact(&w.look, tr("Banned on"), times::day(record.at));
    by.into_iter().chain([on]).collect()
}

/// The same in a line of the dialog, which keeps its room so that the
/// buttons under it stay where they are when the answer comes.
pub fn line(w: &Window, core: &ServerSettings, page: &BansPage, user: &str) -> Option<El> {
    if !traceable(w, core) || panes::beside(w) {
        return None;
    }
    let words = page.record(user).map(|record| {
        let day = times::day(record.at);
        match &record.by {
            Some(by) => i18n::fill(tr("Banned by {0} on {1}"), &[by, &day]),
            None => i18n::fill(tr("Banned on {}"), &[&day]),
        }
    });
    Some(el().w_full().h(18.0).children(words.map(|words| {
        text(words)
            .font(type_::SMALL)
            .color(w.look.secondary)
            .truncate()
    })))
}
