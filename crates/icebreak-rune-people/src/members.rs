//! Member positions come from Discord for a partial list. For a complete
//! list, cache only the extra heading positions, never copies of members.

pub(crate) mod art;
mod row_line;

pub(crate) use art::urls;
pub use art::{animated, plate as nameplate, tag_chip};
pub use row_line::view as activity_line;

use crate::menu::person::WindowMenuPerson;
use icebreak_app_account::prelude::*;
use icebreak_rune_kit::icons;
use icebreak_rune_kit::theme_art::WindowThemeArt;
use std::ops::Range;

use icebreak_app_state::{Action, Navigation, OverlayAction};
use icebreak_model::chat::{ChatMember, Presence};
use icebreak_text::i18n::{self, tr};
use rune::{El, GrowthSpec, ScrollSpec, col, el, row, text};

pub use icebreak_rune_kit::ui::members::Line;
pub use icebreak_rune_kit::ui::members::people;
use icebreak_rune_kit::widgets::{Kind, avatar, small_button};
use icebreak_rune_kit::{
    fonts,
    look::{rgb, type_},
    window::Window,
};
use icebreak_rune_plugins_ui::look::Sized;

pub const WIDTH: f32 = 264.0;
pub(crate) const HEIGHT: f32 = 43.0;
/// The owner's crown, as Discord's.
const CROWN: u32 = 0xf0b132;

pub fn view(w: &Window) -> El {
    let state = w.client.state();
    let look = &w.look;
    let count = w.roster.len(state);
    let owner = owner(w);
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
        let row_prefs = art::RowPrefs::read(w);
        col()
            .key("members/rows")
            .w_full()
            .growth(GrowthSpec::default())
            // Who comes online at the top shows there.
            .scroll_anchor_off_top()
            .virtual_rows(
                count,
                HEIGHT,
                |w: &Window, i| match w.roster.line(w.client.state(), i) {
                    Line::Person(person) => format!("member/{}", person.id).into(),
                    _ => format!("position/{i}").into(),
                },
                move |w: &Window, i| match w.roster.line(w.client.state(), i) {
                    Line::Heading(label) => {
                        let icon = match w.roster.line(w.client.state(), i + 1) {
                            Line::Person(m) => w.icon(m.group_icon.as_deref(), 16., 2.),
                            _ => None,
                        };
                        row()
                            .h(HEIGHT)
                            .w_full()
                            .px(8.)
                            .pt(16.)
                            .gap(4.)
                            .items_center()
                            .children(icon)
                            .child(
                                text(label)
                                    .font(rune::TextStyle::new(14.0, 500.0))
                                    .color(w.look.muted)
                                    .truncate(),
                            )
                    }
                    Line::Person(member) => {
                        let owns = owner.as_deref() == Some(member.id.as_str());
                        person(w, member, row_prefs, owns)
                    }
                    Line::Waiting => row()
                        .h(HEIGHT)
                        .w_full()
                        .px(8.0)
                        .gap(12.0)
                        .items_center()
                        .child(el().size(32.0, 32.0).radius(16.0).fill(w.look.raised))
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
        .fill(if w.compact() { look.sidebar } else { look.chat })
        .children(w.art_under(icebreak_themes::themes::package::art::ArtSurface::Members))
        .children(w.compact().then(|| {
            col()
                .w_full()
                .child(
                    w.panel_head()
                        .child(text(tr("Members")).font(type_::TITLE).color(look.text)),
                )
                .child(icebreak_rune_kit::widgets::line(look))
        }));
    if let Some(activity) = super::activity::panel(w) {
        panel = panel.child(activity);
    }
    if let Some(bar) = member_menu(w) {
        panel = panel
            .child(bar)
            .child(icebreak_rune_kit::widgets::line(look));
    }
    panel.child(
        col()
            .key("members/scroll")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .px(8.0)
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
    let mut buttons = row().w_full().gap(4.0).flex_wrap();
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
    if choices.contains(&icebreak_app_state::MenuChoice::Message) {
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
    if choices.contains(&icebreak_app_state::MenuChoice::AddFriend) {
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
    } else if choices.contains(&icebreak_app_state::MenuChoice::AcceptFriend) {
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
    let decorations = w.prefs.decorations();
    let nameplates = w.prefs.nameplates();
    let server_tags = w.prefs.server_tags();
    let mut ids = Vec::new();
    let urls = w.missing(
        range
            .clone()
            .filter_map(|i| {
                let Line::Person(member) = w.roster.line(state, i) else {
                    return None;
                };
                ids.push(member.id.clone());
                Some(member)
            })
            .flat_map(|member| art::urls(member, decorations, nameplates, server_tags)),
    );
    let shown = Action::Overlay(OverlayAction::VisibleMembers {
        room: room.clone(),
        ids,
    });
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

/// The user id of whoever owns the open server or made the open group DM,
/// whom the list crowns.
fn owner(w: &Window) -> Option<String> {
    let state = w.client.state();
    let room = state.selected.as_deref()?;
    let directory = state.directory_of(room);
    match directory.server_info(room) {
        Some(server) => server.owner,
        None => directory.group_owner(room),
    }
}

fn person(w: &Window, member: &ChatMember, prefs: art::RowPrefs, owns: bool) -> El {
    let look = &w.look;
    let ring = if w.compact() { look.sidebar } else { look.chat };
    let face = avatar(w, member.avatar.as_deref(), &member.name, 32., None, ring);
    let ink = if member.presence == Some(Presence::Offline) {
        look.muted
    } else {
        member
            .color
            .map_or(look.secondary, |color| look.name(color, ring))
    };
    // A role gradient wins over the person's own style, and someone offline
    // is drawn plain.
    let style = member.style.as_ref().filter(|_| {
        member.presence != Some(Presence::Offline)
            && member.color_end.is_none()
            && prefs.name_styles
    });
    let font = style.map_or(11, |style| style.font);
    let mut label = fonts::name_text(font, &member.name, rune::TextStyle::new(16., 500.))
        .color(ink)
        .shrink()
        .truncate();
    if let Some((end, third)) = member.color_end
        && member.presence != Some(Presence::Offline)
        && prefs.name_colours
    {
        label = label.text_gradient(match third {
            Some(last) => rune::Gradient::linear_deg(
                90.,
                [
                    (0., ink),
                    (0.5, look.name(end, ring)),
                    (1., look.name(last, ring)),
                ],
            ),
            None => rune::Gradient::horizontal(ink, look.name(end, ring)),
        });
    }
    if let Some(style) = style {
        label = look.styled(label, style.colors(), ring);
    }
    let mut name = art::badges(
        w,
        member,
        row().w_full().gap(4.).items_center().child(label),
        prefs,
    );
    if owns {
        let what = match w.client.state().navigation {
            Navigation::Server(_) => tr("Server Owner"),
            _ => tr("Group Owner"),
        };
        name = name.child(
            rune::icon(&icons::CROWN, 14.0)
                .color(rgb(CROWN))
                .key("member/owner")
                .label(what)
                .help(what),
        );
    }
    // Discord's boost gem, which says since when, where Settings shows it.
    if let Some(since) = member.boosting_since
        && prefs.boost_gems
    {
        name = name.child(
            rune::icon(&icons::GEM, 14.0)
                .color(rgb(0xff73fa))
                .key("member/boost-gem")
                .help(i18n::fill(
                    tr("Server boosting since {}"),
                    &[&icebreak_rune_kit::times::day(since / 1000)],
                )),
        );
    }
    let mut details = col().grow(1.0).shrink().min_w(0.0).child(name);
    if let Some(activity) = &member.activity {
        let plated = member.nameplate.is_some() && prefs.nameplates;
        let ink = if plated { look.secondary } else { look.muted };
        details = details.child(
            row_line::view(w, &member.activities, activity, ink).pr(if plated { 40. } else { 0. }),
        );
    }
    let user = member.id.clone();
    let menu_user = member.id.clone();
    let item = row()
        .role("button")
        .label(&member.name)
        .focusable(true)
        .w_full()
        .h(40.)
        .px(8.)
        .items_center()
        .gap(12.)
        .radius(6.0)
        .hover(look.hover);
    let (item, face) = art::adorn(w, member, item, face, prefs);
    let face = icebreak_rune_kit::widgets::with_presence(face, look, 32., member.presence, ring);
    row().w_full().h(HEIGHT).child(
        item.child(face)
            .child(details)
            .on_press(move |w: &mut Window| {
                w.member_menu = None;
                w.dispatch(Action::ShowProfile {
                    user: user.clone(),
                    large: false,
                });
            })
            .on_secondary_press(move |w: &mut Window, at, tx| {
                w.felt(tx);
                w.member_menu = None;
                w.open_person_menu(&menu_user, (at.x, at.y), super::menu::CONTEXT_MENU);
            }),
    )
}

/// What a plugin's folded member list shows while only its sliver does
/// (`ui.fold_panes`): each person's face, one under another, with a gap where
/// a heading was.
pub fn sliver(w: &Window) -> El {
    let look = &w.look;
    let count = w.roster.len(w.client.state());
    let rows = col()
        .key("fold/members/rows")
        .w_full()
        .growth(GrowthSpec::default())
        .scroll_anchor_off_top()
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
