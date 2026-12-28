//! Safety Setup and Bans, with Discord's words and colours: each choice of
//! Safety Setup goes to Discord as it's made; Bans lists the server's bans a
//! page at a time, found by username or id, a ban's dialog lifting it.

use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, BanInput, BansPage, MfaRule, SafetyChoice, SafetyPage, ServerSettings, SettingsAction,
    SettingsChoice,
};
use icebreak_model::chat::Permission;
use icebreak_protocol::chat::RoleMember;
use icebreak_text::i18n::{self, later, tr};
use rune::{El, col, el, row, text};

use super::over;
use icebreak_rune_kit::{form, form::Choice};
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    widgets::{Kind, avatar, small_button},
    window::Window,
};

/// Discord's colours for the verification levels and content filters.
pub(super) const GREEN: u32 = 0x23a55a;
const YELLOW: u32 = 0xf0b232;
const ORANGE: u32 = 0xf57731;
const RED: u32 = 0xf23f43;

/// Discord's words for a choice a Community server can't make.
const NOT_FOR_COMMUNITY: &str = later("This option is not available for Community Servers.");

/// A choice of Safety Setup's: its value, title, meaning and colour.
type Level = (u8, &'static str, &'static str, Option<u32>);

const LEVELS: [Level; 5] = [
    (0, later("None"), later("Unrestricted"), None),
    (
        1,
        later("Low"),
        later("Must have a verified email on their Discord account."),
        Some(GREEN),
    ),
    (
        2,
        later("Medium"),
        later("Must also be registered on Discord for longer than 5 minutes."),
        Some(YELLOW),
    ),
    (
        3,
        later("High"),
        later("Must also be a member of this server for longer than 10 minutes."),
        Some(ORANGE),
    ),
    (
        4,
        later("Highest"),
        later("Must have a verified phone on their Discord account."),
        Some(RED),
    ),
];

const FILTERS: [Level; 3] = [
    (
        2,
        later("Filter messages from all members"),
        later("All messages will be filtered for sensitive image-based media."),
        Some(RED),
    ),
    (
        1,
        later("Filter messages from server members without roles"),
        later(
            "Messages from server members without a role will be filtered for sensitive image-based media.",
        ),
        Some(YELLOW),
    ),
    (
        0,
        later("Do not filter"),
        later("Messages will not be filtered for sensitive image-based media."),
        None,
    ),
];

const MODERATORS: &str = later(
    "Moderators must have two-factor authentication enabled to ban, kick, or timeout members and delete messages.",
);

fn choices(levels: &[Level], offered: impl Fn(u8) -> bool, ready: bool) -> Vec<Choice> {
    levels
        .iter()
        .map(|(value, title, meaning, colour)| {
            let offered = offered(*value);
            Choice {
                title: tr(title).to_owned(),
                meaning: Some(if offered {
                    tr(meaning).to_owned()
                } else {
                    tr(NOT_FOR_COMMUNITY).to_owned()
                }),
                colour: colour.map(rgb),
                action: (ready && offered).then(|| {
                    let choice = if levels.len() == 5 {
                        SafetyChoice::Verification(*value)
                    } else {
                        SafetyChoice::ContentFilter(*value)
                    };
                    form::act(SettingsChoice::Safety(choice), |value| {
                        Action::Settings(SettingsAction::ChooseServerSetting(value))
                    })
                }),
            }
        })
        .collect()
}

/// Safety Setup: the verification level, the content filter and whether
/// moderators need two-factor authentication, each saved as it's chosen.
pub fn safety(w: &Window, core: &ServerSettings, page: &SafetyPage) -> El {
    let look = &w.look;
    let community = page.community();
    let rule = w.client.app.mfa_rule(&core.server);
    let ready = !core.saving && page.choosing.is_none();
    let verification = page.verification();
    let filter = page.content_filter();
    let moderators = tr(MODERATORS);
    let only_owner = i18n::fill(
        tr("{} Only the server owner can change this setting if they have 2FA enabled."),
        &[&moderators],
    );
    let (mfa_text, mfa_note) = match (community, rule) {
        (false, MfaRule::OwnerWithoutMfa) => (
            only_owner,
            tr("In order to change this setting, you must have 2FA enabled on your account."),
        ),
        (true, MfaRule::May) => (moderators.to_owned(), ""),
        (true, MfaRule::OwnerWithoutMfa) => (
            i18n::fill(
                tr("{} To change this setting, first enable 2FA on your account."),
                &[&moderators],
            ),
            "",
        ),
        (_, _) => (only_owner, ""),
    };
    let lock = page.mfa_lock(rule);
    let on = page.requires_mfa();
    let mut mfa = form::group([form::switch(
        look,
        "server-settings/require-mfa",
        tr("Require 2FA for moderator actions"),
        Some(lock.map_or(mfa_text.as_str(), |lock| tr(lock))),
        on,
        (ready && lock.is_none()).then(|| {
            form::act(
                SettingsChoice::Safety(SafetyChoice::RequireMfa(!on)),
                |value| Action::Settings(SettingsAction::ChooseServerSetting(value)),
            )
        }),
    )]);
    // The switch says why it's locked itself.
    if lock.is_none() && !mfa_note.is_empty() {
        mfa = mfa.child(
            text(mfa_note)
                .font(type_::SMALL)
                .color(look.secondary)
                .w_full()
                .wrap()
                .padding(10.0)
                .radius(6.0)
                .fill(look.raised),
        );
    }
    col()
        .w_full()
        .gap(20.0)
        .child(form::group([
            form::heading(look, tr("Verification level")),
            form::note(
                look,
                if community {
                    tr(
                        "Members of the server must meet the following criteria before they can send messages. If a member has an assigned role and server onboarding is not enabled, this does not apply.",
                    )
                } else {
                    tr(
                        "Members of the server must meet the following criteria before they can send messages in text channels or initiate a direct message conversation. If a member has an assigned role and server onboarding is not enabled, this does not apply. We recommend setting a verification level for a Community Server.",
                    )
                },
            ),
            form::options(
                look,
                "server-settings/verification",
                choices(&LEVELS, |value| page.offers_verification(value), ready),
                LEVELS.iter().position(|level| level.0 == verification),
            ),
        ]))
        .child(form::group([
            form::heading(look, tr("Sensitive content filters")),
            form::note(
                look,
                tr(
                    "Choose if server members can share image-based media detected by Discord's sensitive content filters. This setting will apply to channels that are not age-restricted.",
                ),
            ),
            form::options(
                look,
                "server-settings/content-filter",
                choices(&FILTERS, |value| page.offers_filter(value), ready),
                FILTERS.iter().position(|level| level.0 == filter),
            ),
        ]))
        .child(mfa)
}

/// Bans: the search, the bans on the page, and the pager.
pub fn bans(w: &Window, page: &BansPage) -> El {
    let look = &w.look;
    let search = form::field(
        look,
        &w.server_settings_ui.ban_query.edit,
        "server-settings/bans-search",
        tr("Search Bans by User Id or Username"),
        tr("Search Bans by User Id or Username"),
        |w| &mut w.server_settings_ui.ban_query.edit,
    )
    .grow(1.0)
    .on_submit(|w: &mut Window, _| {
        w.dispatch(Action::Settings(SettingsAction::Bans(BanInput::Search)));
    });
    let mut searching = row().w_full().gap(8.0).items_center().child(search);
    if !page.fetching {
        searching = searching.child(small_button(
            look,
            "server-settings/bans-search-go",
            tr("Search"),
            Kind::Primary,
            |w| w.dispatch(Action::Settings(SettingsAction::Bans(BanInput::Search))),
        ));
    }
    let mut parts = col()
        .w_full()
        .gap(14.0)
        .child(form::note(
            look,
            tr(
                "Bans by default are by account and IP.\nA user can circumvent an IP ban by using a proxy.\nBan circumvention can be made very hard by enabling phone verification in Safety Setup.",
            ),
        ))
        .child(searching);
    let shown = page.on_page();
    if shown.is_empty() && page.fetching {
        return parts.child(form::note(look, tr("Loading...")));
    }
    if shown.is_empty() {
        return parts.child(empty(
            look,
            tr("No Bans"),
            tr("You haven't banned anybody...\nbut if and when you must, do not hesitate!"),
        ));
    }
    let mut list = col().key("server-settings/bans").w_full().gap(2.0);
    for ban in shown {
        list = list.child(ban_row(w, &ban.user));
    }
    parts = parts.child(list);
    let pages = page.pages();
    if pages > 1 {
        parts = parts.child(form::pager(
            look,
            "server-settings/bans-pager",
            page.page,
            pages,
            |to| Action::Settings(SettingsAction::Bans(BanInput::Page(to))),
        ));
    }
    parts
}

/// A ban: who; a click opens its dialog.
fn ban_row(w: &Window, user: &RoleMember) -> El {
    let look = &w.look;
    let mut names = col().grow(1.0).min_w(0.0).gap(2.0).child(
        text(user.name.clone())
            .font(type_::NAME)
            .color(look.text)
            .truncate(),
    );
    if let Some(username) = &user.username {
        names = names.child(
            text(username.clone())
                .font(type_::SMALL)
                .color(look.secondary)
                .truncate(),
        );
    }
    let id = user.id.clone();
    row()
        .key(format!("server-settings/ban/{}", user.id))
        .role("button")
        .label(user.name.as_str())
        .focusable(true)
        .w_full()
        .h(56.0)
        .px(8.0)
        .gap(12.0)
        .items_center()
        .radius(6.0)
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::Settings(SettingsAction::Bans(BanInput::Open(
                id.clone(),
            ))));
        })
        .child(avatar(
            w,
            Some(user.avatar.as_str()).filter(|url| !url.is_empty()),
            &user.name,
            40.0,
            None,
            look.chat,
        ))
        .child(names)
}

/// The ban shown: whom, why, why it couldn't be lifted, and Revoke Ban and
/// Done for someone who may lift it.
pub fn ban_dialog(w: &Window, core: &ServerSettings, page: &BansPage) -> El {
    let look = &w.look;
    let Some(ban) = page.open_ban() else {
        return el();
    };
    let user = &ban.user;
    // Discord's title is the username alone.
    let name = user.username.as_deref().unwrap_or(&user.name);
    let mut body = col()
        .key("server-settings/ban-dialog")
        .w(w.card_width(440.0))
        .max_w_full()
        .padding(20.0)
        .gap(12.0)
        .radius(12.0)
        .fill(look.sidebar)
        .border(1.0, look.line)
        .child(text(name.to_owned()).font(type_::TITLE).color(look.text))
        .child(
            col()
                .gap(4.0)
                .child(text(tr("Ban Reason")).font(type_::ROW).color(look.text))
                .child(
                    text(
                        ban.reason
                            .clone()
                            .unwrap_or_else(|| tr("No reason provided").to_owned()),
                    )
                    .font(type_::SMALL)
                    .color(look.muted)
                    .w_full()
                    .wrap(),
                ),
        );
    if let Some(error) = &page.open_error {
        body = body.child(form::error(look, error));
    }
    let mut buttons = row().w_full().gap(8.0).child(el().grow(1.0));
    if w.client.app.may(&core.server, Permission::Ban) && !page.unbanning {
        buttons = buttons.child(small_button(
            look,
            "server-settings/ban-dialog/revoke",
            tr("Revoke Ban"),
            Kind::Plain,
            |w| w.dispatch(Action::Settings(SettingsAction::Bans(BanInput::Unban))),
        ));
    } else if page.unbanning {
        buttons = buttons.child(text(tr("Revoking...")).font(type_::SMALL).color(look.muted));
    }
    buttons = buttons.child(small_button(
        look,
        "server-settings/ban-dialog/done",
        tr("Done"),
        Kind::Primary,
        |w| w.dispatch(Action::Settings(SettingsAction::Bans(BanInput::Close))),
    ));
    over(look, body.child(buttons))
}

/// An empty list's title and words, in the middle.
pub(super) fn empty(look: &Look, title: &str, words: &str) -> El {
    col()
        .w_full()
        .py(40.0)
        .gap(8.0)
        .items_center()
        .child(text(title.to_owned()).font(type_::TITLE).color(look.text))
        .child(
            text(words.to_owned())
                .font(type_::BODY)
                .color(look.muted)
                .w_full()
                .wrap()
                .align(rune::Align::Center),
        )
}
