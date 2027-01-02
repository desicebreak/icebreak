//! The account's popover over its card at the foot of the sidebar: the
//! account as Discord's own card shows it, Edit Profile, the Discord status
//! to choose, the custom status, Copy User ID and User Settings. With
//! Discord accounts linked, Switch Accounts opens its list beside the card,
//! to choose the account to use or go on to Manage Accounts. The custom
//! status's dialog is in `editor`.

pub mod editor;

use icebreak_app_state::{Action, PlaceAction, SettingsAction};
use icebreak_model::chat::{AccountPresence, Playing, Presence};
use icebreak_protocol::chat::DiscordAccount;
use icebreak_rune_kit::{icons, motion, status_text};
use icebreak_text::i18n::{self, later, tr};
use rune::{El, ScrollSpec, col, el, row, text};

pub use icebreak_rune_kit::ui::status::Popover;
use icebreak_rune_kit::{
    look::{rgb, type_},
    widgets::{avatar, line, presence_color},
    window::Window,
};

/// The popover's width and its rows' height.
const POPOVER: f32 = 300.0;
const ROW: f32 = 36.0;
/// The accounts' list's width.
const FLYOUT: f32 = 220.0;

/// Discord's statuses, their labels and descriptions.
const STATUSES: [(AccountPresence, &str, &str); 4] = [
    (AccountPresence::Online, later("Online"), ""),
    (AccountPresence::Idle, later("Idle"), ""),
    (
        AccountPresence::DoNotDisturb,
        later("Do Not Disturb"),
        later("You won't get message notifications."),
    ),
    (
        AccountPresence::Invisible,
        later("Invisible"),
        later("You'll appear offline."),
    ),
];

pub fn presence_label(status: AccountPresence) -> &'static str {
    STATUSES
        .iter()
        .find(|(key, ..)| *key == status)
        .map_or("Online", |(_, name, _)| tr(name))
}

/// The presence a dot shows for an account's status.
pub fn dot(status: Option<AccountPresence>, preview: bool) -> Presence {
    match status {
        Some(AccountPresence::Online) => Presence::Online,
        Some(AccountPresence::Idle) => Presence::Idle,
        Some(AccountPresence::DoNotDisturb) => Presence::DoNotDisturb,
        Some(AccountPresence::Invisible) => Presence::Offline,
        None if preview => Presence::Online,
        None => Presence::Offline,
    }
}

pub trait WindowStatus {
    /// The popover opens, or closes, over the account card.
    fn toggle_account_popover(&mut self);
}

impl WindowStatus for Window {
    fn toggle_account_popover(&mut self) {
        self.account_ui.open = !self.account_ui.open;
        self.account_ui.popover = Popover::default();
        if self.account_ui.open {
            self.dispatch(Action::LoadOwnProfile);
        }
    }
}

/// A row of the popover's: its words, which press does.
fn menu_row(w: &Window, key: &str, label: &str, press: impl Fn(&mut Window) + 'static) -> El {
    let look = &w.look;
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .w_full()
        .h(w.tap(ROW))
        .px(8.0)
        .items_center()
        .radius(4.0)
        .hover(look.hover)
        .on_press(press)
        .on_hover_change(pointed(false))
        .child(text(label).font(type_::ROW).color(look.text).grow(1.0))
}

/// The pointer came to a row: Switch Accounts opens its list (`lists`), and
/// any other closes it.
fn pointed(lists: bool) -> impl Fn(&mut Window, bool, &mut rune::Tx) {
    move |w, inside, tx| {
        if inside {
            let popover = &mut w.account_ui.popover;
            let mut open = popover.switching.then_some(());
            popover.pending.point(&mut open, lists.then_some(()), tx);
            popover.switching = open.is_some();
        }
    }
}

fn group(w: &Window, rows: El) -> El {
    col()
        .w_full()
        .padding(8.0)
        .gap(2.0)
        .radius(8.0)
        .fill(w.look.raised)
        .child(rows)
}

fn status_option(w: &Window, status: AccountPresence, name: &str, note: &str, on: bool) -> El {
    let look = &w.look;
    let mut words = col().grow(1.0).min_w(0.0).child(
        text(name)
            .font(if on { type_::NAME } else { type_::ROW })
            .color(if on { look.text } else { look.secondary }),
    );
    if !note.is_empty() {
        words = words.child(text(note).font(type_::SMALL).color(look.muted).wrap());
    }
    let mut item = row()
        .key(format!("account/status/{}", status.as_wire()))
        .role("button")
        .label(name)
        .focusable(true)
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(10.0)
        .items_center()
        .radius(4.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.account_ui.open = false;
            w.dispatch(Action::SetStatus(status));
        })
        .child(
            el().size(12.0, 12.0)
                .radius(6.0)
                .fill(presence_color(look, dot(Some(status), false))),
        )
        .child(words);
    if on {
        item = item.child(rune::icon(&icons::CHECK, 16.0).color(look.accent));
    }
    item
}

/// The popover's top: the banner (its picture, else its colour), the
/// avatar over it, and the name with the username, tag and badges.
fn header(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let name = state
        .discord()
        .name
        .clone()
        .or_else(|| state.primary().signed_in.clone())
        .unwrap_or_else(|| tr("Preview").to_owned());
    let profile = state.discord().profile.as_deref();
    let ground = w.banner_ground(
        profile.and_then(|profile| profile.theme),
        profile.and_then(|profile| profile.accent),
        state.discord().avatar.as_deref(),
    );
    let banner = profile
        .and_then(|profile| w.banner(profile.banner.as_deref(), 72.0))
        .unwrap_or_else(|| el().w_full().h(72.0).fill(ground));
    let face = avatar(
        w,
        state.discord().avatar.as_deref(),
        &name,
        64.0,
        Some(dot(state.discord().presence, state.preview)),
        look.raised,
    );
    col()
        .w_full()
        .child(banner)
        .child(
            row()
                .w_full()
                .px(16.0)
                .child(el().h(0.0).child(el().absolute(0.0, -32.0).child(face)))
                .child(el().h(36.0)),
        )
        .child(col().w_full().px(16.0).pt(8.0).child(match profile {
            Some(profile) => crate::profile_head::names(w, &w.look, profile, false),
            None => text(name).font(type_::TITLE).color(look.text).truncate(),
        }))
}

/// How long a game has run, in Discord's words.
fn played_for(elapsed_ms: u64) -> String {
    let minutes = elapsed_ms / 60_000;
    match (minutes / 60, minutes % 60) {
        (0, 0) => tr("less than a minute").into(),
        (0, minutes) => i18n::fill(tr("{} min"), &[&minutes]),
        (hours, 0) => i18n::fill(tr("{} hr"), &[&hours]),
        (hours, minutes) => i18n::fill(tr("{0} hr {1} min"), &[&hours, &minutes]),
    }
}

/// The game this account plays, as Discord's popover shows it.
fn playing_card(w: &Window, playing: &Playing) -> El {
    let look = &w.look;
    let mut lines = col()
        .gap(4.0)
        .child(
            text(tr("Playing"))
                .font(type_::HEADING)
                .color(look.secondary),
        )
        .child(
            text(&playing.name)
                .font(type_::NAME)
                .color(look.text)
                .truncate(),
        );
    if let Some(started) = playing.started_ms {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        lines = lines.child(
            text(played_for(now.saturating_sub(started)))
                .font(type_::SMALL)
                .color(rgb(0x43b581)),
        );
    }
    col()
        .key("account/playing")
        .w_full()
        .padding(12.0)
        .radius(8.0)
        .fill(look.raised)
        .child(lines)
}

/// The popover and its layer, over the sidebar's foot; on a phone a sheet from
/// the bottom.
pub fn popover(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let status = state.discord().presence.unwrap_or_default();
    let custom = state.discord().custom_status.is_some();

    let mut body = col().w_full().padding(16.0).pt(8.0).gap(12.0);
    if let Some(words) = state
        .discord()
        .custom_status
        .as_ref()
        .and_then(status_text::own)
    {
        body = body.child(status_text::whole(w, &words, look.secondary, type_::ROW));
    }
    if let Some(playing) = &state.discord().playing {
        body = body.child(playing_card(w, playing));
    }

    let mut first = col()
        .w_full()
        .gap(2.0)
        .child(menu_row(
            w,
            "account/edit-profile",
            tr("Edit Profile"),
            |w| {
                w.account_ui.open = false;
                w.dispatch(Action::Place(PlaceAction::EditProfile));
            },
        ))
        .child(line(look))
        .child(
            row()
                .key("account/status-row")
                .role("button")
                .label(presence_label(status))
                .focusable(true)
                .w_full()
                .h(w.tap(ROW))
                .px(8.0)
                .gap(8.0)
                .items_center()
                .radius(4.0)
                .hover(look.hover)
                .on_press(|w: &mut Window| {
                    w.account_ui.popover.expanded = !w.account_ui.popover.expanded;
                })
                .on_hover_change(pointed(false))
                .child(
                    el().size(12.0, 12.0)
                        .radius(6.0)
                        .fill(presence_color(look, dot(Some(status), false))),
                )
                .child(
                    text(presence_label(status))
                        .font(type_::ROW)
                        .color(look.secondary)
                        .grow(1.0),
                )
                .child(motion::chevron(
                    w.account_ui.popover.expanded,
                    16.0,
                    look.muted,
                )),
        );
    if w.account_ui.popover.expanded {
        let mut options = col().w_full().gap(2.0);
        for (key, name, note) in STATUSES {
            options = options.child(status_option(w, key, tr(name), tr(note), key == status));
        }
        first = first.child(options);
    }
    first = first.child(menu_row(
        w,
        "account/custom-status",
        if custom {
            tr("Change custom status")
        } else {
            tr("Set a custom status")
        },
        |w| {
            w.account_ui.open = false;
            w.dispatch(Action::Settings(SettingsAction::OpenStatusEditor));
        },
    ));

    let mut second = col().w_full().gap(2.0);
    let accounts = !state.discord().saved.is_empty();
    if accounts {
        second = second
            .child(
                row()
                    .key("account/switch-accounts")
                    .role("button")
                    .label(tr("Switch Accounts"))
                    .focusable(true)
                    .w_full()
                    .h(w.tap(ROW))
                    .px(8.0)
                    .items_center()
                    .radius(4.0)
                    .fill(if w.account_ui.popover.switching {
                        look.hover
                    } else {
                        look.raised
                    })
                    .hover(look.hover)
                    .on_press(|w: &mut Window| {
                        w.account_ui.open = false;
                        w.dispatch(Action::Settings(SettingsAction::OpenManageAccounts));
                    })
                    .on_hover_change(pointed(true))
                    .child(
                        text(tr("Switch Accounts"))
                            .font(type_::ROW)
                            .color(look.text)
                            .grow(1.0),
                    )
                    .child(rune::icon(&icons::CHEVRON_RIGHT, 16.0).color(look.muted)),
            )
            .child(line(look));
    }
    if let Some(id) = state.discord().user.clone() {
        second = second.child(
            menu_row(w, "account/copy-id", tr("Copy User ID"), |_| {}).on_press(
                move |w: &mut Window, tx: &mut rune::Tx| {
                    w.account_ui.open = false;
                    tx.copy(&id);
                },
            ),
        );
    }
    second = second.child(menu_row(
        w,
        "account/open-settings",
        tr("User Settings"),
        |w| {
            w.account_ui.open = false;
            w.open_settings();
        },
    ));

    body = body.child(group(w, first)).child(group(w, second));
    if w.compact() {
        let list = col()
            .key("account/popover")
            .w_full()
            .child(header(w))
            .child(body);
        return icebreak_rune_kit::mobile::bottom_sheet(w, "account/popover-sheet", list, |w| {
            w.account_ui.open = false;
        });
    }
    let card = col()
        .key("account/popover")
        .w(POPOVER)
        .max_h(620.0)
        .radius(8.0)
        .clip_rounded(8.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(
            col()
                .key("account/popover-scroll")
                .w_full()
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(header(w))
                .child(body),
        );

    let mut at = motion::popover(
        row().gap(4.0).items_end().child(card),
        rune::Side::Top,
        rune::Align::Start,
    );
    if w.account_ui.popover.switching && accounts {
        at = at.child(flyout(w, &state.discord().saved, &state.discord().active));
    }
    motion::layer(
        el().key("account/popover-layer")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .on_press(|w: &mut Window| w.account_ui.open = false)
            .child(
                el().absolute(72.0, 0.0)
                    .h_full()
                    .pb(62.0)
                    .child(col().h_full().child(el().grow(1.0)).child(at)),
            ),
    )
}

/// Switch Accounts' list: the accounts linked here, the one in use ticked,
/// and Manage Accounts under them.
fn flyout(w: &Window, accounts: &[DiscordAccount], active: &str) -> El {
    let look = &w.look;
    let mut list = col()
        .key("account/flyout")
        .on_hover_change(|w: &mut Window, inside: bool, _: &mut rune::Tx| {
            if inside {
                w.account_ui.popover.pending.keep();
            }
        })
        .w(FLYOUT)
        .padding(8.0)
        .gap(2.0)
        .radius(8.0)
        .fill(look.sidebar)
        .border(1.0, look.line);
    for account in accounts {
        let id = account.id.clone();
        let in_use = account.id == active;
        let mut item = row()
            .key(format!("account/switch/{}", account.id))
            .role("button")
            .label(account.label())
            .focusable(true)
            .w_full()
            .h(w.tap(ROW))
            .px(8.0)
            .gap(8.0)
            .items_center()
            .radius(4.0)
            .hover(look.hover)
            .on_press(move |w: &mut Window| {
                w.account_ui.open = false;
                w.dispatch(Action::SwitchAccount(
                    icebreak_model::network::Network::Discord,
                    id.clone(),
                ));
            })
            .child(avatar(
                w,
                account.avatar.as_deref(),
                account.label(),
                24.0,
                None,
                look.sidebar,
            ))
            .child(
                text(account.label())
                    .font(type_::NAME)
                    .color(look.text)
                    .grow(1.0)
                    .truncate(),
            );
        if in_use {
            item = item.child(
                el().size(16.0, 16.0)
                    .radius(8.0)
                    .fill(look.accent)
                    .center()
                    .child(rune::icon(&icons::CHECK, 14.0).color(look.on_accent)),
            );
        }
        list = list.child(item);
    }
    list.child(line(look)).child(menu_row(
        w,
        "account/manage-accounts",
        tr("Manage Accounts"),
        |w| {
            w.account_ui.open = false;
            w.dispatch(Action::Settings(SettingsAction::OpenManageAccounts));
        },
    ))
}
