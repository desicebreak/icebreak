//! Discord: the linked account, the settings Discord keeps for it, and
//! the blocked and ignored accounts.

use icebreak_app_state::{Action, SettingsAction};
use icebreak_model::{chat::Blocked, network::Network};
use icebreak_protocol::chat::RelationshipChange;
use icebreak_text::i18n::{self, tr};
use rune::{El, col, row, text};

use super::{
    catalog::{Card, Key},
    form,
    voice::linked,
};
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, avatar, button, small_button},
    window::Window,
};

/// How many more accounts See more shows, as Discord's client.
const STEP: usize = 5;

/// Show me as idle: kept, and the away watcher reads it as it next looks.
pub(super) fn set_show_idle(w: &mut Window, on: bool) {
    w.prefs.show_idle = on;
    w.prefs.put("show_idle", &on);
}

/// The accounts of a list that show: the first few, or all once See more was
/// pressed.
fn shown(list: &[Blocked], open: bool) -> &[Blocked] {
    &list[..if open {
        list.len()
    } else {
        STEP.min(list.len())
    }]
}

/// Has the pictures of the blocked and ignored accounts that show loaded.
pub(super) fn sync(w: &mut Window) {
    if !w.settings.open || w.settings.section != super::Section::Discord {
        return;
    }
    let ui = &w.areas.settings;
    let discord = w.client.state().discord();
    let people = shown(&discord.blocked, ui.blocked_open)
        .iter()
        .chain(shown(&discord.ignored_list, ui.ignored_open));
    let pictures = w.missing(people.filter_map(|person| person.avatar.as_deref()));
    w.load(pictures);
}

pub(super) fn page(w: &Window) -> El {
    let look = &w.look;
    if !linked(w) {
        return col()
            .w_full()
            .gap(12.0)
            .child(form::note(
                w,
                tr("Link your Discord account to see its servers and DMs in Icebreak, and join its calls. The login stays on this device."),
            ))
            .child(crate::signin::panel(w, Network::Discord));
    }
    let state = w.client.state();
    let prefs = &w.prefs;
    let mut page = col().w_full().gap(16.0);
    if icebreak_app_state::signs_in(icebreak_model::network::Network::Matrix) {
        let unlink = form::line_row(
            w,
            "settings/discord/unlink",
            tr("Unlink Discord"),
            tr("Signs Icebreak out of Discord on this device."),
            Some(button(
                look,
                "settings/discord/unlink/button",
                tr("Unlink Discord"),
                Kind::Danger,
                Some(|w| w.dispatch(Action::RemoveAccount(Network::Discord, None))),
            )),
        );
        page = page.child(form::titled(w, tr("Account"), vec![unlink]));
    }
    let sync = vec![
        form::switch(
            w,
            "settings/hidden-channels",
            Key::HiddenChannels,
            prefs.show_hidden_channels,
            |w| {
                let next = !w.prefs.show_hidden_channels;
                w.prefs.set_show_hidden_channels(next);
                w.dispatch(Action::ShowHiddenChannels(next));
            },
        ),
        form::switch(
            w,
            "settings/sync-reads",
            Key::SyncReads,
            prefs.sync_discord_reads,
            |w| {
                let next = !w.prefs.sync_discord_reads;
                w.prefs.set_sync_discord_reads(next);
                w.dispatch(Action::SyncDiscordReads(next));
            },
        ),
        form::switch(
            w,
            "settings/show-idle",
            Key::ShowIdle,
            prefs.show_idle,
            |w| {
                let next = !w.prefs.show_idle;
                set_show_idle(w, next);
            },
        ),
        form::switch(
            w,
            "settings/hide-blocked",
            Key::HideBlocked,
            prefs.hide_blocked,
            |w| {
                let next = !w.prefs.hide_blocked;
                w.prefs.set_hide_blocked(next);
                w.dispatch(Action::HideBlocked(next));
            },
        ),
    ];
    page = page.child(form::card(w, Card::DiscordSync, sync));
    let ui = &w.areas.settings;
    if !state.discord().blocked.is_empty() {
        page = page.child(people(
            w,
            "blocked",
            tr("Blocked accounts"),
            &state.discord().blocked,
            ui.blocked_open,
            tr("Unblock"),
            RelationshipChange::Unblock,
        ));
    }
    if !state.discord().ignored_list.is_empty() {
        page = page.child(people(
            w,
            "ignored",
            tr("Ignored accounts"),
            &state.discord().ignored_list,
            ui.ignored_open,
            tr("Unignore"),
            RelationshipChange::Unignore,
        ));
    }
    page
}

/// The blocked or the ignored accounts: the first few, or all once See
/// more was pressed, each with the button that takes it off the list.
fn people(
    w: &Window,
    which: &'static str,
    title: &str,
    list: &[Blocked],
    open: bool,
    undo_label: &'static str,
    undo: RelationshipChange,
) -> El {
    let look = &w.look;
    let count = list.len();
    let people = shown(list, open);
    let shown = people.len();
    let mut out = col()
        .key(format!("settings/{which}"))
        .w_full()
        .gap(6.0)
        .child(text(title).font(type_::NAME).color(look.text))
        .child(
            text(i18n::trn("{n} account", "{n} accounts", count))
                .font(type_::SMALL)
                .color(look.secondary),
        );
    for person in people {
        let id = person.id.clone();
        let mut names = col().grow(1.0).min_w(0.0).child(
            text(&person.name)
                .font(type_::NAME)
                .color(look.text)
                .truncate(),
        );
        if let Some(username) = &person.username {
            names = names.child(
                text(username)
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .truncate(),
            );
        }
        out = out.child(
            row()
                .w_full()
                .gap(12.0)
                .py(4.0)
                .items_center()
                .child(avatar(
                    w,
                    person.avatar.as_deref(),
                    &person.name,
                    36.0,
                    None,
                    look.chat,
                ))
                .child(names)
                .child(small_button(
                    look,
                    format!("settings/{which}/{}", person.id),
                    undo_label,
                    Kind::Plain,
                    move |w| {
                        w.dispatch(Action::Settings(SettingsAction::ChangeRelationship {
                            user: id.clone(),
                            change: undo,
                            location: "ContextMenu",
                        }));
                    },
                )),
        );
    }
    if count > shown {
        let more = i18n::fill(tr("See {} more"), &[&(count - shown).min(STEP)]);
        out = out.child(small_button(
            look,
            format!("settings/{which}/more"),
            more,
            Kind::Plain,
            move |w| {
                let ui = &mut w.areas.settings;
                if which == "blocked" {
                    ui.blocked_open = true;
                } else {
                    ui.ignored_open = true;
                }
            },
        ));
    }
    out
}
