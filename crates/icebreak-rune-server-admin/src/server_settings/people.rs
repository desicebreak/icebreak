//! Members, with Discord's words: the server's members a page at a time,
//! found by name or id on Enter, each row opening its member's profile and
//! its More Options their moderation.

use icebreak_app_account::prelude::*;
use icebreak_app_state::{
    Action, MEMBER_PAGE_SIZES, MEMBER_SORTS, MemberInput, MembersPage, ServerSettings,
    SettingsAction,
};
use icebreak_model::chat::{Permission, ServerRole};
use icebreak_protocol::chat::{JoinMethod, ListedMember};
use icebreak_rune_kit::icons;
use icebreak_text::{
    clock,
    i18n::{self, tr},
};
use rune::{Align, El, col, el, row, text, text_input};

use super::Drop;
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::type_,
    widgets::{Kind, avatar},
    window::Window,
};
use icebreak_rune_people::person_dialog;

/// When Discord's ids start, in Unix milliseconds.
const DISCORD_EPOCH: u64 = 1_420_070_400_000;

/// Members: the search and the order, the members on the page, and the
/// footer's page size, count and pager.
pub fn members(w: &Window, core: &ServerSettings, page: &MembersPage) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let join_method = app.may(&core.server, Permission::ManageServer);
    let search = text_input(&w.server_settings_ui.member_search.edit, type_::ROW)
        .key("server-settings/members-search")
        .label(tr("Search by username or id"))
        .placeholder(tr("Search by username or id"), look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .h(w.tap(40.0))
        .px(12.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.server_settings_ui.member_search.edit)
        .on_submit(|w: &mut Window, _| {
            let typed = w.server_settings_ui.member_search.edit.text.clone();
            w.dispatch(Action::Settings(SettingsAction::Members(
                MemberInput::Search(typed),
            )));
        });
    let sort = form::dropdown(
        w,
        Drop::MembersSort,
        MEMBER_SORTS
            .iter()
            .map(|name| tr(name).to_owned())
            .collect(),
        usize::from(page.sort.max(1) - 1),
        (1..=MEMBER_SORTS.len() as u8)
            .map(|sort| {
                form::act(MemberInput::Sort(sort), |value| {
                    Action::Settings(SettingsAction::Members(value))
                })
            })
            .collect(),
        true,
    );
    let title = text(if page.searched() {
        tr("Search Results")
    } else {
        tr("Recent Members")
    })
    .font(type_::TITLE)
    .color(look.text);
    let top = if w.compact() {
        col()
            .gap(10.0)
            .child(title)
            .child(search.w_full())
            .child(sort)
    } else {
        row()
            .gap(12.0)
            .items_center()
            .child(title.grow(1.0))
            .child(search.w(240.0))
            .child(col().w(240.0).child(sort))
    };
    let mut parts = col().w_full().gap(14.0).child(top.w_full());
    if page.indexing {
        parts = parts.child(form::note(
            look,
            tr("Before searching, we need to index this server. Give us a bit."),
        ));
    }
    let shown = page.on_page();
    if shown.is_empty() && page.fetching() {
        if !page.indexing {
            parts = parts.child(form::note(look, tr("Loading...")));
        }
    } else if shown.is_empty() {
        parts = parts.child(
            text(tr("No members match these search results."))
                .font(type_::BODY)
                .color(look.secondary)
                .w_full()
                .align(Align::Center)
                .py(40.0),
        );
    } else {
        let roles = app.server_roles(&core.server);
        let now = clock::now_ms();
        if !w.compact() {
            parts = parts.child(member_headings(look, join_method));
        }
        let mut list = col().key("server-settings/members").w_full().gap(2.0);
        for listed in shown {
            list = list.child(member_row(w, listed, &roles, join_method, now));
        }
        parts = parts.child(list);
    }
    parts.child(members_footer(w, page))
}

/// The signals column's width, and the room of the row's More Options.
const SIGNALS_WIDTH: f32 = 64.0;
const MORE_WIDTH: f32 = 36.0;

/// Members' column headings, in the shares of the rows under them.
fn member_headings(look: &icebreak_rune_kit::look::Look, join_method: bool) -> El {
    let name = |words: &str, share: f32| {
        text(words.to_owned())
            .font(type_::SMALL)
            .color(look.secondary)
            .grow(share)
            .w(0.0)
            .truncate()
    };
    let mut cells = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(10.0)
        .items_center()
        .child(
            row()
                .grow(3.0)
                .w(0.0)
                .gap(10.0)
                .child(el().w(32.0))
                .child(text(tr("NAME")).font(type_::SMALL).color(look.secondary)),
        )
        .child(name(tr("MEMBER SINCE"), 1.5))
        .child(name(tr("JOINED DISCORD"), 1.5));
    if join_method {
        cells = cells.child(name(tr("JOIN METHOD"), 1.5));
    }
    cells = cells.child(name(tr("ROLES"), 1.5)).child(
        text(tr("SIGNALS"))
            .font(type_::SMALL)
            .color(look.secondary)
            .w(SIGNALS_WIDTH)
            .truncate(),
    );
    row()
        .w_full()
        .px(8.0)
        .gap(8.0)
        .child(cells)
        .child(el().w(MORE_WIDTH))
}

/// A member: their avatar, name in their highest coloured role's colour
/// and username, when they joined here and Discord, how, their roles,
/// Discord's safety signals, and More Options, which opens their
/// moderation under the row. A phone's row has room for the name, the
/// roles and the signals; the profile it opens has the dates.
fn member_row(
    w: &Window,
    listed: &ListedMember,
    roles: &[ServerRole],
    join_method: bool,
    now: u64,
) -> El {
    let look = &w.look;
    let person = &listed.person;
    let held: Vec<&ServerRole> = if listed.roles.is_empty() {
        Vec::new()
    } else {
        let held_ids: std::collections::HashSet<&str> =
            listed.roles.iter().map(String::as_str).collect();
        roles
            .iter()
            .filter(|role| held_ids.contains(role.id.as_str()))
            .collect()
    };
    // Discord colours a name by its highest coloured role.
    let name_ink = held
        .iter()
        .find_map(|role| role.color.filter(|colour| *colour != 0))
        .map_or(look.text, |color| look.name(color, look.chat));
    let mut names = col().grow(1.0).min_w(0.0).gap(1.0).child(
        text(person.name.clone())
            .font(type_::NAME)
            .color(name_ink)
            .truncate(),
    );
    if let Some(username) = &person.username {
        names = names.child(
            text(username.clone())
                .font(type_::SMALL)
                .color(look.secondary)
                .truncate(),
        );
    }
    let created = person
        .id
        .parse::<u64>()
        .map_or(now, |id| (id >> 22) + DISCORD_EPOCH);
    let cell = |words: String, ink, share: f32| {
        text(words)
            .font(type_::SMALL)
            .color(ink)
            .grow(share)
            .w(0.0)
            .truncate()
    };
    let face = Some(person.avatar.as_str()).filter(|url| !url.is_empty());
    let mut cells = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(10.0)
        .items_center()
        .child(
            row()
                .grow(3.0)
                .w(0.0)
                .gap(10.0)
                .items_center()
                .child(avatar(w, face, &person.name, 32.0, None, look.chat))
                .child(names),
        )
        .children((!w.compact()).then(|| {
            cell(
                ago(now.saturating_sub(listed.joined) / 1000, false),
                look.secondary,
                1.5,
            )
        }))
        .children((!w.compact()).then(|| {
            cell(
                ago(now.saturating_sub(created) / 1000, true),
                look.secondary,
                1.5,
            )
        }));
    if join_method && !w.compact() {
        let (method, unknown) = self::join_method(&listed.joined_by);
        cells = cells.child(cell(
            method,
            if unknown { look.muted } else { look.text },
            1.5,
        ));
    }
    let role_words = match held.as_slice() {
        [] => String::new(),
        [only] => only.name.clone(),
        [first, rest @ ..] => format!("{} +{}", first.name, rest.len()),
    };
    cells = cells.child(cell(role_words, look.secondary, 1.5));
    let mut signals = Vec::new();
    if listed.unusual_dms {
        signals
            .push(tr("Sent excessive DMs to non-friend server members in last 24 hrs").to_owned());
    }
    if listed.timed_out_until > now {
        let left = (listed.timed_out_until - now).div_ceil(1000);
        signals.push(i18n::fill(tr("Timed out for {}"), &[&time_left(left)]));
    }
    if listed.spammer {
        signals.push(tr("Engaged in suspected spam activity").to_owned());
    }
    if listed.quarantined {
        signals
            .push(tr("User can't talk in server until they change their member name").to_owned());
    }
    let signal_mark =
        (!signals.is_empty()).then(|| icons::draw(&icons::TRIANGLE_ALERT, 18.0, look.danger));
    if !w.compact() || signal_mark.is_some() {
        let mark = row().children(signal_mark).help(signals.join("\n"));
        cells = cells.child(if w.compact() {
            mark
        } else {
            mark.w(SIGNALS_WIDTH)
        });
    }
    let user = person.id.clone();
    let open = w.server_settings_ui.menu.as_deref() == Some(user.as_str());
    let profile_user = user.clone();
    let menu_user = user.clone();
    let line = row()
        .key(format!("server-settings/member/{user}"))
        .role("button")
        .label(person.name.as_str())
        .focusable(true)
        .w_full()
        .h(52.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(6.0)
        .fill(if open { look.active } else { look.chat })
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::ShowProfile {
                user: profile_user.clone(),
                large: true,
            });
        })
        .child(cells)
        .child(icons::icon_button(
            look,
            format!("server-settings/member/{user}/more"),
            &icons::ELLIPSIS,
            tr("More"),
            Kind::Plain,
            move |w| {
                let menu = &mut w.server_settings_ui.menu;
                *menu = (menu.as_deref() != Some(menu_user.as_str())).then(|| menu_user.clone());
            },
        ));
    if !open {
        return line;
    }
    let mut buttons = row().w_full().gap(6.0).flex_wrap().px(48.0).pb(8.0);
    let moderation = person_dialog::moderation(w, &user);
    if moderation.is_empty() {
        buttons = buttons.child(form::note(look, tr("Nothing you may do here.")));
    }
    for button in moderation {
        buttons = buttons.child(button);
    }
    col().w_full().child(line).child(buttons)
}

/// Members' footer: the page size while there are more than the smallest
/// page holds, how many in all, and the pager while there's more than a
/// page.
fn members_footer(w: &Window, page: &MembersPage) -> El {
    let look = &w.look;
    let total = page.count();
    let count = if page.members.is_empty() && page.fetching() {
        "...".to_owned()
    } else {
        total.to_string()
    };
    let mut footer = col().w_full().gap(8.0);
    let mut line = row().w_full().gap(8.0).items_center();
    if total > MEMBER_PAGE_SIZES[0] as u64 {
        let size = form::dropdown(
            w,
            Drop::MembersPageSize,
            MEMBER_PAGE_SIZES.iter().map(ToString::to_string).collect(),
            MEMBER_PAGE_SIZES
                .iter()
                .position(|size| *size == page.page_size)
                .unwrap_or(0),
            MEMBER_PAGE_SIZES
                .iter()
                .map(|size| {
                    form::act(MemberInput::PageSize(*size), |value| {
                        Action::Settings(SettingsAction::Members(value))
                    })
                })
                .collect(),
            true,
        );
        line = line
            .child(text(tr("Showing")).font(type_::SMALL).color(look.secondary))
            .child(col().w(90.0).child(size))
            .child(
                text(i18n::fill(tr("members of {}"), &[&count]))
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .grow(1.0),
            );
    } else {
        line = line.child(
            text(i18n::fill(
                if total == 1 {
                    tr("Showing {} member")
                } else {
                    tr("Showing {} members")
                },
                &[&count],
            ))
            .font(type_::SMALL)
            .color(look.secondary)
            .grow(1.0),
        );
    }
    footer = footer.child(line);
    if total > page.page_size as u64 || page.fetching() {
        footer = footer.child(form::pager(
            look,
            "server-settings/members-pager",
            page.page,
            page.pages(),
            |to| Action::Settings(SettingsAction::Members(MemberInput::Page(to))),
        ));
    }
    footer
}

fn ago(seconds: u64, account: bool) -> String {
    const DAY: u64 = 86_400;
    match seconds {
        0..DAY if account => tr("<1 day ago").to_owned(),
        0..60 => tr("just now").to_owned(),
        60..3_600 => i18n::trn("{n} min ago", "{n} mins ago", (seconds / 60) as usize),
        3_600..DAY => i18n::trn("{n} hr ago", "{n} hrs ago", (seconds / 3_600) as usize),
        // Discord's months are 30 days, and its years 360.
        DAY..2_592_000 => i18n::trn("{n} day ago", "{n} days ago", (seconds / DAY) as usize),
        2_592_000..31_104_000 => i18n::trn(
            "{n} month ago",
            "{n} months ago",
            (seconds / 2_592_000) as usize,
        ),
        _ => i18n::trn(
            "{n} year ago",
            "{n} years ago",
            (seconds / 31_104_000) as usize,
        ),
    }
}

/// The time left, as Discord's timeout tooltip counts it: "2h 3m 10s".
fn time_left(seconds: u64) -> String {
    let parts = [
        (seconds / 86_400, "d"),
        (seconds / 3_600 % 24, "h"),
        (seconds / 60 % 60, "m"),
        (seconds % 60, "s"),
    ];
    let first = parts.iter().position(|(count, _)| *count > 0).unwrap_or(3);
    parts[first..]
        .iter()
        .map(|(count, unit)| format!("{count}{unit}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// How a member joined, as Members' Join Method names it, and whether
/// Discord doesn't say.
fn join_method(joined: &JoinMethod) -> (String, bool) {
    let label = match joined {
        JoinMethod::Unknown => return (tr("Unknown").to_owned(), true),
        JoinMethod::Bot => tr("Bot Invite").to_owned(),
        JoinMethod::Integration(kind) => match kind.as_deref() {
            Some("twitch") => tr("Twitch (Integration)").to_owned(),
            Some("youtube") => tr("YouTube (Integration)").to_owned(),
            _ => tr("Integration").to_owned(),
        },
        JoinMethod::Discovery => tr("Server Discovery").to_owned(),
        JoinMethod::Hub => tr("Student Hub").to_owned(),
        JoinMethod::Invite(code) | JoinMethod::Vanity(code) => code.clone(),
        JoinMethod::Manual(Some(code)) => i18n::fill(tr("Manual Verification ({})"), &[&code]),
        JoinMethod::Manual(None) => tr("Manual Verification").to_owned(),
        JoinMethod::LinkedChannel => tr("Linked Channel").to_owned(),
    };
    (label, false)
}
