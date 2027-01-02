//! Members: the server's members in one list, found by name or id and
//! narrowed by its columns, the next of them fetched before the end comes
//! into view and only the rows in view built. Ticked members are banned or
//! given a role together, and Prune kicks those long gone.

mod columns;
pub mod dialogs;
mod filters;
mod row;
mod words;

use std::rc::Rc;

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{MEMBER_SORTS, MemberInput, MembersPage, ServerSettings, SettingsPage};
use icebreak_model::chat::Permission;
use icebreak_rune_kit::{
    form, icons,
    look::type_,
    sheet,
    widgets::{Kind, small_button},
    window::Window,
};
use icebreak_text::{
    clock,
    i18n::{self, tr},
};
use rune::{Align, El, GrowthSpec, col, el, text, text_input};

use super::Drop;
use columns::Columns;
use row::{ROW, Roles, select};
pub use words::created;

/// Members still to come, drawn as empty rows in their places.
const TO_COME: usize = 12;

/// The open Members.
pub fn page(w: &Window) -> Option<&MembersPage> {
    match &w.client.state().server_settings.as_ref()?.page {
        Some(SettingsPage::Members(page)) => Some(page),
        _ => None,
    }
}

pub fn members(w: &Window, core: &ServerSettings, page: &MembersPage) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let method = app.may(&core.server, Permission::ManageServer);
    let (across, width) = columns::lists(sheet::wide_room(w));
    let columns = Columns::of(width, method);
    let roles = Rc::new(Roles::new(app.server_roles(&core.server)));

    let mut top = col().w_full().gap(10.0).pt(10.0).fill(look.chat);
    top = top.child(if page.selected.is_empty() {
        toolbar(w, core, page)
    } else {
        ticked(w, core, page)
    });
    top = top
        .children(filters::bar(w, page, method, w.compact()))
        .children(filters::panel(w, page, &roles));
    if page.indexing {
        top = top.child(form::note(
            look,
            tr("Before searching, we need to index this server. Give us a bit."),
        ));
    }
    if !w.compact() {
        // The search and the headings stay over the rows.
        top = top
            .child(
                rune::row()
                    .w_full()
                    .gap(columns::BETWEEN)
                    .child(filters::headings(w, page, &columns).w(width))
                    .children((across > 1).then(|| filters::names(w, &columns).w(width))),
            )
            .sticky_top(0.0);
    }

    let mut body = col().w_full().child(top);
    if page.members.is_empty() {
        body = body.children(empty(w, page));
    } else {
        body = body
            .child(rows(page, (across, width, columns), roles))
            .child(end(w, page));
    }
    let mut parts = col().w_full().gap(20.0);
    if let Some(on) = page.in_channels().filter(|_| method) {
        parts = parts.child(
            form::switch(
                look,
                "server-settings/members-in-channels",
                tr("Show Members in Channel List"),
                Some(tr(
                    "In Discord's apps, this lists the members page over the server's channels, where moderators see who joined lately and who was flagged for unusual activity.",
                )),
                on,
                (!page.switching).then(|| form::act(MemberInput::ShowInChannels, select)),
            )
            .max_w(900.0),
        );
    }
    parts.child(body)
}

/// The search, the order and Prune beside the list's name.
fn toolbar(w: &Window, core: &ServerSettings, page: &MembersPage) -> El {
    let look = &w.look;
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
            w.dispatch(select(MemberInput::Search(typed)));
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
            .map(|sort| form::act(MemberInput::Sort(sort), select))
            .collect(),
        true,
    );
    let prune = w.client.app.may_prune(&core.server).then(|| {
        small_button(
            look,
            "server-settings/members-prune",
            tr("Prune"),
            Kind::Danger,
            |w| w.dispatch(select(MemberInput::AskPrune)),
        )
        .h(w.tap(40.0))
        .px(16.0)
    });
    let title = text(if page.searched() {
        tr("Search Results")
    } else {
        tr("Recent Members")
    })
    .font(type_::TITLE)
    .color(look.text);
    let count = (!page.members.is_empty()).then(|| {
        text(i18n::trn(
            "{n} member",
            "{n} members",
            usize::try_from(page.count()).unwrap_or(usize::MAX),
        ))
        .font(type_::SMALL)
        .color(look.secondary)
    });
    if w.compact() {
        return col()
            .w_full()
            .gap(10.0)
            .child(
                rune::row()
                    .w_full()
                    .gap(10.0)
                    .items_center()
                    .child(title)
                    .child(el().grow(1.0).w(0.0))
                    .children(count)
                    .children(prune),
            )
            .child(search.w_full())
            .child(sort);
    }
    let wide = sheet::wide_room(w) >= 1150.0;
    rune::row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(
            rune::row()
                .grow(1.0)
                .w(0.0)
                .h(40.0)
                .gap(10.0)
                .items_center()
                .child(title)
                .children(count),
        )
        .child(search.w(if wide { 360.0 } else { 210.0 }))
        .child(col().w(if wide { 290.0 } else { 268.0 }).child(sort))
        .children(prune)
}

/// What the ticked members can have done to them, in the toolbar's place.
fn ticked(w: &Window, core: &ServerSettings, page: &MembersPage) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let ids: Vec<String> = page
        .members
        .iter()
        .filter(|member| page.selected.contains(&member.person.id))
        .map(|member| member.person.id.clone())
        .collect();
    let mut bar = rune::row()
        .key("server-settings/members-ticked")
        .w_full()
        .min_h(40.0)
        .gap(10.0)
        .flex_wrap()
        .items_center()
        .child(
            text(i18n::trn(
                "{n} member selected",
                "{n} members selected",
                page.selected.len(),
            ))
            .font(type_::TITLE)
            .color(look.text),
        );
    if app.may_bulk_ban(&core.server) {
        bar = bar.child(small_button(
            look,
            "server-settings/members-ticked/ban",
            tr("Ban"),
            Kind::Danger,
            |w| {
                w.server_settings_ui.reason = Default::default();
                w.dispatch(select(MemberInput::AskBan));
            },
        ));
    }
    if app.may(&core.server, Permission::ManageRoles) && !app.givable_roles(&core.server).is_empty()
    {
        bar = bar.child(small_button(
            look,
            "server-settings/members-ticked/role",
            tr("Give Role"),
            Kind::Plain,
            |w| w.dispatch(select(MemberInput::AskRole)),
        ));
    }
    bar.child(
        rune::row()
            .key("server-settings/members-ticked/copy")
            .role("button")
            .label(tr("Copy User IDs"))
            .focusable(true)
            .h(30.0)
            .px(10.0)
            .gap(6.0)
            .center()
            .radius(6.0)
            .fill(look.button())
            .hover(look.lift(look.button()))
            .child(icons::draw(&icons::COPY, 14.0, look.text))
            .child(
                text(tr("Copy User IDs"))
                    .font(type_::SMALL)
                    .color(look.text),
            )
            .on_press(move |_: &mut Window, tx: &mut rune::Tx| tx.copy(ids.join(", "))),
    )
    .child(small_button(
        look,
        "server-settings/members-ticked/clear",
        tr("Clear selection"),
        Kind::Plain,
        |w| w.dispatch(select(MemberInput::SelectNone)),
    ))
}

/// The rows in view, of those fetched and, while Discord has more, the next
/// in their places: `across` members on each line.
fn rows(
    page: &MembersPage,
    (across, width, columns): (usize, f32, Columns),
    roles: Rc<Roles>,
) -> El {
    let more = page.more && page.failed.is_none();
    let count = page.members.len() + if more { TO_COME } else { 0 };
    let now = clock::now_ms();
    col()
        .key("server-settings/members")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            count.div_ceil(across),
            ROW,
            move |w: &Window, line| {
                let first = self::page(w).and_then(|page| page.members.get(line * across));
                match first {
                    Some(member) => format!("server-settings/members/{}", member.person.id).into(),
                    None => format!("server-settings/members/to-come/{line}").into(),
                }
            },
            move |w: &Window, line| {
                let Some(page) = self::page(w) else {
                    return el();
                };
                let first = line * across;
                let cells = (first..first + across).map(|at| {
                    let cell = rune::row().w(width);
                    match page.members.get(at) {
                        Some(member) => cell.child(row::view(
                            w,
                            member,
                            &roles,
                            &columns,
                            page.selected.contains(&member.person.id),
                            now,
                        )),
                        None if at < count && more => cell.child(row::waiting(&w.look)),
                        None => cell,
                    }
                });
                rune::row()
                    .w_full()
                    .h(ROW)
                    .gap(columns::BETWEEN)
                    .children(cells)
            },
        )
        .on_visible_rows(move |w: &mut Window, lines| {
            let view = lines.start * across..lines.end * across;
            if self::page(w).is_some_and(|page| page.view != view) {
                w.dispatch(select(MemberInput::View(view)));
            }
            false
        })
}

fn failure(w: &Window, why: &str) -> El {
    let look = &w.look;
    col()
        .key("server-settings/members-failed")
        .w_full()
        .gap(10.0)
        .py(16.0)
        .items_center()
        .child(form::error(look, why))
        .child(small_button(
            look,
            "server-settings/members-retry",
            tr("Try Again"),
            Kind::Primary,
            |w| w.dispatch(select(MemberInput::Retry)),
        ))
}

/// What the list ends with: why no more came, or that there are no more.
fn end(w: &Window, page: &MembersPage) -> El {
    if let Some((_, why)) = &page.failed {
        return failure(w, why);
    }
    if page.more {
        return el();
    }
    text(tr("You've reached the end."))
        .key("server-settings/members-end")
        .font(type_::SMALL)
        .color(w.look.muted)
        .w_full()
        .align(Align::Center)
        .py(16.0)
}

/// A list with no one in it.
fn empty(w: &Window, page: &MembersPage) -> Option<El> {
    let look = &w.look;
    if let Some((_, why)) = &page.failed {
        return Some(failure(w, why));
    }
    if page.fetching() {
        return (!page.indexing).then(|| {
            col()
                .w_full()
                .label(tr("Loading..."))
                .children((0..TO_COME).map(|_| row::waiting(look)))
        });
    }
    Some(
        text(tr("No members match these search results."))
            .font(type_::BODY)
            .color(look.secondary)
            .w_full()
            .align(Align::Center)
            .py(40.0),
    )
}
