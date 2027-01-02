//! Bans, with Discord's words: every ban in columns, each with its reason,
//! narrowed as the search is typed, more coming as the list nears its end.
//! A wide page has the chosen ban's details beside the list; on a narrow
//! one a ban opens its dialog, where Revoke Ban is either way.

use std::ops::Range;

use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, BanInput, BansPage, ServerSettings, SettingsAction, SettingsPage,
};
use icebreak_model::chat::Permission;
use icebreak_protocol::chat::{Ban, SettingsSection};
use icebreak_text::i18n::{self, tr};
use rune::{El, Transition, col, el, row, text};

use super::{ban_record, moderation::empty, over, panes};
use icebreak_rune_kit::{
    form, icons,
    look::{Look, type_},
    sheet,
    widgets::{Kind, avatar, small_button},
    window::Window,
};

/// The narrowest a column of bans is, and the room between two.
const COLUMN: f32 = 340.0;
const BETWEEN: f32 = 10.0;
/// A ban's height with the room under it.
const ROW: f32 = 86.0;
/// How tall what's over the panes is, with the room under it.
const OVER: f32 = 104.0;
/// When Discord's ids start, in Unix seconds.
const DISCORD_EPOCH: u64 = 1_420_070_400;

fn input(input: BanInput) -> Action {
    Action::Settings(SettingsAction::Bans(input))
}

pub fn bans(w: &Window, core: &ServerSettings, page: &BansPage) -> El {
    let look = &w.look;
    let beside = panes::beside(w);
    let parts = col()
        .w_full()
        .gap(14.0)
        .child(advice(w, core))
        .child(search(w, page));
    if page.matches.is_empty() {
        return parts.child(nothing(look, page));
    }
    if !beside {
        return parts
            .child(how_many(look, page))
            .child(list(page, 1, false));
    }
    let room = sheet::wide_room(w);
    let high = panes::height(w, OVER);
    let details = (room * 0.26).clamp(340.0, 640.0);
    let listed = room - details - panes::GAP;
    let columns = (((listed - 16.0 + BETWEEN) / (COLUMN + BETWEEN)) as usize).max(1);
    let bans = col()
        .w_full()
        .padding(12.0)
        .gap(10.0)
        .child(how_many(look, page))
        .child(list(page, columns, true));
    parts.child(
        row()
            .w_full()
            .gap(panes::GAP)
            .items_start()
            .child(panes::pane(look, "server-settings/bans-list", "list", high, bans).w(listed))
            .child(
                panes::pane(
                    look,
                    "server-settings/ban-details",
                    page.chosen_ban().map_or("", |ban| &ban.user.id),
                    high,
                    chosen(w, core, page),
                )
                .w(details),
            ),
    )
}

/// Discord's words on getting round a ban, with the way to Safety Setup
/// where this account may open it.
fn advice(w: &Window, core: &ServerSettings) -> El {
    let look = &w.look;
    let words = text(tr(
        "Bans by default are by account and IP. A user can circumvent an IP ban by using a proxy. Ban circumvention can be made very hard by enabling phone verification in Safety Setup.",
    ))
    .font(type_::CONTEXT)
    .color(look.secondary)
    .wrap();
    let may = w
        .client
        .app
        .settings_sections(&core.server)
        .contains(&SettingsSection::Safety);
    if w.compact() {
        return words.w_full();
    }
    row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(words.shrink().min_w(0.0))
        .children(may.then(|| {
            small_button(
                look,
                "server-settings/bans-safety",
                tr("Safety Setup"),
                Kind::Plain,
                |w| {
                    w.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
                        SettingsSection::Safety,
                    )));
                },
            )
        }))
}

fn search(w: &Window, page: &BansPage) -> El {
    let look = &w.look;
    let field = form::field(
        look,
        &w.server_settings_ui.ban_query.edit,
        "server-settings/bans-search",
        tr("Search Bans by User Id or Username"),
        tr("Search Bans by User Id or Username"),
        |w| &mut w.server_settings_ui.ban_query.edit,
    )
    .on_submit(|w: &mut Window, _| w.dispatch(input(BanInput::Search)));
    let field = if w.compact() {
        field.grow(1.0).w(0.0)
    } else {
        field.w(460.0)
    };
    let mut searching = row().w_full().gap(8.0).items_center().child(field);
    if !page.fetching && !page.query.trim().is_empty() && !page.asked() {
        searching = searching.child(small_button(
            look,
            "server-settings/bans-search-go",
            tr("Search"),
            Kind::Primary,
            |w| w.dispatch(input(BanInput::Search)),
        ));
    }
    searching
}

/// How many bans the list has, and whether that's all of them.
fn how_many(look: &Look, page: &BansPage) -> El {
    let count = i18n::trn("{n} ban", "{n} bans", page.matches.len());
    let words = if page.may_have_more() {
        i18n::fill(tr("{} loaded, more as you scroll"), &[&count])
    } else if page.more && !page.asked() {
        i18n::fill(
            tr("{} among those loaded. Search asks Discord for more."),
            &[&count],
        )
    } else {
        count
    };
    text(words).font(type_::SMALL).color(look.secondary)
}

fn nothing(look: &Look, page: &BansPage) -> El {
    if page.fetching {
        return form::note(look, tr("Loading..."));
    }
    if page.query.trim().is_empty() {
        return empty(
            look,
            tr("No Bans"),
            tr("You haven't banned anybody...\nbut if and when you must, do not hesitate!"),
        );
    }
    empty(
        look,
        tr("No Bans"),
        if page.asked() || !page.more {
            tr("No ban matches that name or id.")
        } else {
            tr("None of the bans loaded match. Search asks Discord for more.")
        },
    )
}

fn open_page(w: &Window) -> Option<&BansPage> {
    match w.client.state().server_settings.as_ref()?.page.as_ref()? {
        SettingsPage::Bans(page) => Some(page),
        _ => None,
    }
}

/// The bans, `columns` to a line, and what's under the last.
fn list(page: &BansPage, columns: usize, choosing: bool) -> El {
    let lines = page.matches.len().div_ceil(columns);
    let foot = page.may_have_more() || page.fetching;
    col()
        .key("server-settings/bans")
        .child_exit(Transition::none())
        .w_full()
        .virtual_rows(
            lines + usize::from(foot),
            ROW,
            move |w: &Window, line| {
                let first = open_page(w).and_then(|page| page.at(line * columns));
                match first {
                    Some(ban) if line < lines => format!("bans-line/{}", ban.user.id).into(),
                    _ => "bans-foot".into(),
                }
            },
            move |w: &Window, line| {
                let Some(page) = open_page(w) else {
                    return el();
                };
                if line >= lines {
                    return end(w, page);
                }
                let places = line * columns..(line + 1) * columns;
                row()
                    .w_full()
                    .h(ROW)
                    .pb(BETWEEN)
                    .gap(BETWEEN)
                    .children(places.map(|place| {
                        let cell = el().grow(1.0).w(0.0).h_full();
                        match page.at(place) {
                            Some(ban) => cell.child(card(w, page, ban, choosing)),
                            None => cell,
                        }
                    }))
            },
        )
        .on_visible_rows(move |w: &mut Window, range| {
            seen(w, range.start * columns..range.end * columns)
        })
}

/// The bans at `places` are on the screen: their avatars load, and the next
/// batch once the last ones are near.
fn seen(w: &mut Window, places: Range<usize>) -> bool {
    let Some(page) = open_page(w) else {
        return false;
    };
    let places = places.start..places.end.min(page.matches.len());
    if page.seen == places {
        return false;
    }
    w.dispatch(input(BanInput::Seen(places)));
    if !w.client.state().preview {
        let urls = open_page(w)
            .map(|page| w.missing(page.on_screen().map(|ban| ban.user.avatar.as_str())));
        w.load(urls.unwrap_or_default());
    }
    true
}

/// What's under the last ban: more coming, or Load More.
fn end(w: &Window, page: &BansPage) -> El {
    let look = &w.look;
    let foot = row().w_full().h(44.0).gap(12.0).items_center();
    if page.fetching {
        return foot.child(
            text(tr("Loading..."))
                .font(type_::SMALL)
                .color(look.secondary),
        );
    }
    foot.child(small_button(
        look,
        "server-settings/bans-more",
        tr("Load More"),
        Kind::Plain,
        |w| w.dispatch(input(BanInput::More)),
    ))
}

fn face(w: &Window, ban: &Ban, side: f32) -> El {
    avatar(
        w,
        Some(ban.user.avatar.as_str()).filter(|url| !url.is_empty()),
        &ban.user.name,
        side,
        None,
        w.look.chat,
    )
}

/// A ban: who, and why. Beside its details a press chooses it; alone, it
/// opens its dialog.
fn card(w: &Window, page: &BansPage, ban: &Ban, choosing: bool) -> El {
    let look = &w.look;
    let user = &ban.user;
    let chosen = choosing
        && page
            .chosen_ban()
            .is_some_and(|known| known.user.id == user.id);
    let mut names = row().w_full().gap(6.0).items_center().child(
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
        .checked(chosen)
        .focusable(true)
        .w_full()
        .h_full()
        .px(12.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .fill(if chosen { look.active } else { look.raised })
        .hover(if chosen { look.active } else { look.hover })
        .on_press(move |w: &mut Window| {
            w.dispatch(input(if choosing {
                BanInput::Choose(id.clone())
            } else {
                BanInput::Open(id.clone())
            }));
        })
        .child(face(w, ban, 40.0))
        .child(
            col().grow(1.0).w(0.0).gap(3.0).child(names).child(
                text(
                    ban.reason
                        .clone()
                        .unwrap_or_else(|| tr("No reason provided").to_owned()),
                )
                .font(type_::CONTEXT)
                .color(look.secondary)
                .w_full()
                .max_lines(2),
            ),
        )
}

/// The chosen ban in full, with Revoke Ban, which asks first.
fn chosen(w: &Window, core: &ServerSettings, page: &BansPage) -> El {
    let look = &w.look;
    let Some(ban) = page.chosen_ban() else {
        return el();
    };
    let user = &ban.user;
    let mut names = col().grow(1.0).w(0.0).gap(2.0).child(
        text(user.name.clone())
            .font(type_::TITLE)
            .color(look.text)
            .w_full()
            .wrap(),
    );
    if let Some(username) = &user.username {
        names = names.child(
            text(username.clone())
                .font(type_::ROW)
                .color(look.secondary)
                .w_full()
                .wrap(),
        );
    }
    let made = user
        .id
        .parse::<u64>()
        .ok()
        .map(|id| (id >> 22) / 1000 + DISCORD_EPOCH);
    let mut facts = row().w_full().flex_wrap().gap(16.0).child(panes::id(
        look,
        "server-settings/ban-copy",
        tr("User ID"),
        &user.id,
    ));
    if let Some(made) = made {
        facts = facts.child(panes::fact(
            look,
            tr("Account made"),
            icebreak_rune_kit::times::day(made),
        ));
    }
    let revoke = if w.client.app.may(&core.server, Permission::Ban) {
        let id = user.id.clone();
        row().child(small_button(
            look,
            "server-settings/ban-revoke",
            tr("Revoke Ban"),
            Kind::Danger,
            move |w| w.dispatch(input(BanInput::Open(id.clone()))),
        ))
    } else {
        row()
            .gap(8.0)
            .items_center()
            .child(icons::draw(&icons::LOCK, 16.0, look.secondary))
            .child(
                text(tr("Revoking a ban takes the Ban Members permission."))
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .wrap()
                    .shrink()
                    .min_w(0.0),
            )
    };
    col()
        .w_full()
        .padding(20.0)
        .gap(22.0)
        .child(
            row()
                .w_full()
                .gap(14.0)
                .items_center()
                .child(face(w, ban, 64.0))
                .child(names),
        )
        .child(
            col()
                .w_full()
                .gap(8.0)
                .child(panes::heading(look, tr("Ban Reason")))
                .child(panes::reason(
                    look,
                    ban.reason
                        .as_deref()
                        .unwrap_or_else(|| tr("No reason provided")),
                    ban.reason.is_some(),
                )),
        )
        // Over the facts, two of which come later and would move it.
        .child(revoke)
        .child(facts.children(ban_record::facts(w, page, &user.id)))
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
    body = body.children(ban_record::line(w, core, page, &user.id));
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
