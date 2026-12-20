//! Member positions come from Discord for a partial list. For a complete
//! list, cache only the extra heading positions, never copies of members.

use icebreak_core::application::prelude::*;
use std::{
    ops::Range,
    sync::{Arc, Weak},
};

use icebreak_core::{
    application::{Action, AppState},
    chat::{ChatMember, Presence, Role},
    i18n::{self, tr},
};
use rune::{El, GrowthSpec, ScrollSpec, col, el, row, text};

use super::kit::{Kind, avatar, small_button};
use crate::{
    look::{rgb, type_},
    plugins::look::Sized,
    window::Window,
};

pub const WIDTH: f32 = 226.0;
const HEIGHT: f32 = 44.0;

#[derive(Default)]
pub struct Roster {
    pub open: Option<bool>,
    source: Weak<Vec<ChatMember>>,
    headings: Vec<(usize, String)>,
    told: Option<(u64, Range<usize>)>,
}

enum Line<'a> {
    Heading(&'a str),
    Person(&'a ChatMember),
    Waiting,
}

fn people(state: &AppState) -> Option<&Arc<Vec<ChatMember>>> {
    state.members.as_ref()?.as_ref().ok()
}

impl Roster {
    pub fn follow(&mut self, state: &AppState) {
        let Some(members) = people(state).filter(|_| state.member_rows.is_none()) else {
            self.source = Weak::new();
            self.headings.clear();
            return;
        };
        if std::ptr::eq(self.source.as_ptr(), Arc::as_ptr(members)) {
            return;
        }
        self.source = Arc::downgrade(members);
        self.headings.clear();
        let mut i = 0;
        while let Some(member) = members.get(i) {
            let count = members[i..]
                .iter()
                .take_while(|m| {
                    m.group == member.group && (member.group.is_some() || m.role == member.role)
                })
                .count();
            let label = member.group.clone().unwrap_or_else(|| {
                let role = match member.role {
                    Role::Admin => tr("ADMINS"),
                    Role::Moderator => tr("MODERATORS"),
                    Role::Member => tr("MEMBERS"),
                };
                format!("{role} — {count}")
            });
            self.headings.push((i + self.headings.len(), label));
            i += count;
        }
    }

    fn len(&self, state: &AppState) -> usize {
        state.member_rows.as_ref().map_or_else(
            || people(state).map_or(0, |members| members.len() + self.headings.len()),
            |rows| rows.total,
        )
    }

    fn line<'a>(&'a self, state: &'a AppState, index: usize) -> Line<'a> {
        let at = if let Some(rows) = &state.member_rows {
            if let Ok(i) = rows.headings.binary_search_by_key(&index, |h| h.0) {
                return Line::Heading(&rows.headings[i].1);
            }
            rows.members.binary_search(&index).ok()
        } else {
            match self.headings.binary_search_by_key(&index, |h| h.0) {
                Ok(i) => return Line::Heading(&self.headings[i].1),
                Err(prior) => index.checked_sub(prior),
            }
        };
        at.and_then(|i| people(state)?.get(i))
            .map_or(Line::Waiting, Line::Person)
    }
}

pub fn view(w: &Window) -> El {
    let state = w.client.state();
    let look = &w.look;
    let count = w.roster.len(state);
    let list = if count == 0 {
        let status = match &state.members {
            Some(Err(error)) => *error,
            Some(Ok(_)) => tr("No one else has joined yet."),
            None => tr("Loading members..."),
        };
        text(status.to_owned())
            .font(type_::ROW)
            .color(look.muted)
            .wrap()
            .padding(12.0)
    } else {
        col()
            .key("members/rows")
            .w_full()
            .growth(GrowthSpec::default())
            .virtual_rows(
                count,
                HEIGHT,
                |w: &Window, i| match w.roster.line(w.client.state(), i) {
                    Line::Person(person) => format!("member/{}", person.id).into(),
                    _ => format!("position/{i}").into(),
                },
                |w: &Window, i| match w.roster.line(w.client.state(), i) {
                    Line::Heading(label) => row().h(HEIGHT).w_full().px(10.0).pt(16.0).child(
                        text(label)
                            .font(type_::HEADING)
                            .color(w.look.muted)
                            .truncate(),
                    ),
                    Line::Person(member) => person(w, member),
                    Line::Waiting => row()
                        .h(HEIGHT)
                        .w_full()
                        .px(10.0)
                        .gap(10.0)
                        .items_center()
                        .child(el().size(30.0, 30.0).radius(15.0).fill(w.look.raised))
                        .child(el().size(100.0, 10.0).radius(5.0).fill(w.look.raised)),
                },
            )
            .on_visible_rows(visible)
    };
    let mut panel = col()
        .key("members")
        .w(w.side(w.plugin_size(Sized::MembersWidth).unwrap_or(WIDTH)))
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
        .children(w.art_under(icebreak_themes::themes::package::art::ArtSurface::Members))
        .child(
            row()
                .w_full()
                .h(48.0)
                .px(16.0)
                .items_center()
                .children(w.back_lead())
                .child(text(tr("Members")).font(type_::TITLE).color(look.text)),
        )
        .child(super::kit::line(look));
    if let Some(activity) = super::activity::panel(w) {
        panel = panel.child(activity);
    }
    if let Some(bar) = member_menu(w) {
        panel = panel.child(bar).child(super::kit::line(look));
    }
    panel.child(
        col()
            .key("members/scroll")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .px(6.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(list),
    )
}

fn member_menu(w: &Window) -> Option<El> {
    let user = w.member_menu.as_ref()?;
    let state = w.client.state();
    let look = &w.look;
    let name = people(state)
        .and_then(|list| list.iter().find(|m| m.id == *user))
        .map(|m| m.name.as_str())?;
    let choices = w.client.app.person_choices(user);
    let mut buttons = row().w_full().gap(4.0).wrap();
    let id = user.clone();
    buttons = buttons.child(small_button(
        look,
        "member-menu/profile",
        tr("Profile"),
        Kind::Plain,
        move |w| {
            w.member_menu = None;
            w.dispatch(Action::ShowProfile {
                user: id.clone(),
                large: false,
            });
        },
    ));
    if choices.contains(&icebreak_core::application::MenuChoice::Message) {
        let id = user.clone();
        buttons = buttons.child(small_button(
            look,
            "member-menu/message",
            tr("Message"),
            Kind::Primary,
            move |w| {
                w.member_menu = None;
                w.dispatch(Action::MessagePerson(id.clone()));
            },
        ));
    }
    if choices.contains(&icebreak_core::application::MenuChoice::AddFriend) {
        let id = user.clone();
        buttons = buttons.child(small_button(
            look,
            "member-menu/add-friend",
            tr("Add Friend"),
            Kind::Plain,
            move |w| {
                w.member_menu = None;
                w.dispatch(Action::Befriend(id.clone()));
            },
        ));
    } else if choices.contains(&icebreak_core::application::MenuChoice::AcceptFriend) {
        let id = user.clone();
        buttons = buttons.child(small_button(
            look,
            "member-menu/accept-friend",
            tr("Accept"),
            Kind::Primary,
            move |w| {
                w.member_menu = None;
                w.dispatch(Action::Befriend(id.clone()));
            },
        ));
    }
    for button in super::person_dialog::moderation(w, user) {
        buttons = buttons.child(button);
    }
    Some(
        col()
            .key("member-menu")
            .w_full()
            .padding(8.0)
            .gap(6.0)
            .fill(look.chat)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(6.0)
                    .child(
                        text(name)
                            .font(type_::NAME)
                            .color(look.text)
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(small_button(
                        look,
                        "member-menu/close",
                        tr("Close"),
                        Kind::Plain,
                        |w| w.member_menu = None,
                    )),
            )
            .child(buttons),
    )
}

fn visible(w: &mut Window, range: Range<usize>) -> bool {
    if range.is_empty() || w.client.state().preview {
        return false;
    }
    let state = w.client.state();
    let Some(room) = state.selected.as_ref() else {
        return false;
    };
    let mut ids = Vec::new();
    let urls = w.missing(range.clone().filter_map(|i| {
        let Line::Person(member) = w.roster.line(state, i) else {
            return None;
        };
        ids.push(member.id.clone());
        member.avatar.as_deref()
    }));
    let shown = Action::VisibleMembers {
        room: room.clone(),
        ids,
    };
    if state.member_rows.is_some()
        && w.roster.told.as_ref() != Some(&(state.selection_version, range.clone()))
    {
        w.roster.told = Some((state.selection_version, range.clone()));
        w.dispatch(Action::MemberRowsInView {
            first: range.start,
            last: range.end - 1,
        });
    }
    w.dispatch(shown);
    w.load(urls);
    false
}

fn person(w: &Window, member: &ChatMember) -> El {
    let look = &w.look;
    let face = avatar(
        w,
        member.avatar.as_deref(),
        &member.name,
        32.0,
        member.presence,
        look.sidebar,
    );
    let ink = if member.presence == Some(Presence::Offline) {
        look.muted
    } else {
        member.color.map_or(look.text, rgb)
    };
    let mut name = row().w_full().gap(4.0).items_center().child(
        text(&member.name)
            .font(type_::ROW)
            .color(ink)
            .shrink()
            .truncate(),
    );
    if member.bot {
        name = name.child(text(tr("APP")).font(type_::SMALL).color(look.muted));
    }
    // Discord's boost gem, which says since when, where Settings shows it.
    if let Some(since) = member.boosting_since
        && w.prefs.flag("boost_gems", true)
    {
        name = name.child(text("💎").font(type_::SMALL).help(i18n::fill(
            tr("Server boosting since {}"),
            &[&icebreak_core::clock::day(since / 1000)],
        )));
    }
    let mut details = col().grow(1.0).shrink().min_w(0.0).child(name);
    if let Some(activity) = &member.activity {
        let single = activity.replace('\n', " ");
        details = details.child(text(single).font(type_::SMALL).color(look.muted).truncate());
    }
    let user = member.id.clone();
    let menu_user = member.id.clone();
    row()
        .role("button")
        .label(&member.name)
        .focusable(true)
        .w_full()
        .h(HEIGHT)
        .px(8.0)
        .items_center()
        .gap(10.0)
        .radius(6.0)
        .hover(look.hover)
        .child(face)
        .child(details)
        .on_press(move |w: &mut Window| {
            w.member_menu = None;
            w.dispatch(Action::ShowProfile {
                user: user.clone(),
                large: false,
            });
        })
        .on_secondary_press(move |w: &mut Window, at, _| {
            w.member_menu = None;
            w.open_person_menu(&menu_user, (at.x, at.y), super::menu::CONTEXT_MENU);
        })
}

/// What a plugin's folded member list shows while only its sliver does
/// (`ui.fold_panes`): each person's face, one under another, with a gap where
/// a heading was.
pub(crate) fn sliver(w: &Window) -> El {
    let look = &w.look;
    let count = w.roster.len(w.client.state());
    let rows = col()
        .key("fold/members/rows")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            count,
            HEIGHT,
            |w: &Window, i| match w.roster.line(w.client.state(), i) {
                Line::Person(person) => format!("fold/member/{}", person.id).into(),
                _ => format!("fold/position/{i}").into(),
            },
            |w: &Window, i| match w.roster.line(w.client.state(), i) {
                Line::Person(member) => {
                    let user = member.id.clone();
                    row()
                        .role("button")
                        .label(&member.name)
                        .help(&member.name)
                        .focusable(true)
                        .w_full()
                        .h(HEIGHT)
                        .center()
                        .radius(6.0)
                        .hover(w.look.hover)
                        .child(avatar(
                            w,
                            member.avatar.as_deref(),
                            &member.name,
                            32.0,
                            member.presence,
                            w.look.sidebar,
                        ))
                        .on_press(move |w: &mut Window| {
                            w.dispatch(Action::ShowProfile {
                                user: user.clone(),
                                large: false,
                            });
                        })
                }
                _ => row().w_full().h(HEIGHT),
            },
        );
    col()
        .key("fold/members/sliver")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
        .child(
            col()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(rows),
        )
}
