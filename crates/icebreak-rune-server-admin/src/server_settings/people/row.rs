//! One member's row: a tick box, their avatar and names, when they joined
//! here and Discord and how, their roles, their id, Discord's signals, and
//! the row's buttons.

use std::collections::HashMap;

use icebreak_app_state::{Action, MemberInput, SettingsAction};
use icebreak_model::chat::ServerRole;
use icebreak_protocol::chat::ListedMember;
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    widgets::avatar,
    window::Window,
};
use icebreak_rune_people::menu::person::{CONTEXT_MENU, WindowMenuPerson, pressed_at};
use icebreak_text::{clock, i18n::tr};
use rune::{El, col, el, row, text};

use super::super::chips;
use super::{
    columns::{Columns, GAP, SIDE},
    words,
};

/// A row's height.
pub const ROW: f32 = 54.0;

/// The server's roles, highest first, and each one's place by id.
pub struct Roles {
    pub list: Vec<ServerRole>,
    places: HashMap<String, usize>,
}

impl Roles {
    pub fn new(list: Vec<ServerRole>) -> Self {
        let places = list
            .iter()
            .enumerate()
            .map(|(at, role)| (role.id.clone(), at))
            .collect();
        Self { list, places }
    }

    /// Those of `ids` the server has, highest first.
    pub fn held(&self, ids: &[String]) -> Vec<&ServerRole> {
        let mut places: Vec<usize> = ids
            .iter()
            .filter_map(|id| self.places.get(id).copied())
            .collect();
        places.sort_unstable();
        places.into_iter().map(|at| &self.list[at]).collect()
    }
}

pub fn select(input: MemberInput) -> Action {
    Action::Settings(SettingsAction::Members(input))
}

/// A tick box that takes a press of its own.
pub fn tick(look: &Look, key: String, label: &str, ticked: bool, input: MemberInput) -> El {
    row()
        .key(key)
        .role("checkbox")
        .label(label)
        .focusable(true)
        .size(20.0, 30.0)
        .center()
        .child(icons::checkbox(look, ticked))
        .on_press(move |w: &mut Window| w.dispatch(select(input.clone())))
}

/// The member at a place not fetched yet.
pub fn waiting(look: &Look) -> El {
    row()
        .w_full()
        .h(ROW)
        .px(SIDE)
        .gap(GAP)
        .items_center()
        .child(el().w(20.0))
        .child(el().size(36.0, 36.0).radius(18.0).fill(look.raised))
        .child(el().size(140.0, 10.0).radius(5.0).fill(look.raised))
}

fn date(look: &Look, columns: &Columns, width: f32, now: u64, then: u64, account: bool) -> El {
    let ago = words::ago(now.saturating_sub(then) / 1000, account);
    let cell = col()
        .w(width)
        .gap(1.0)
        .child(text(ago).font(type_::SMALL).color(look.text).truncate());
    if columns.full {
        return cell.child(
            text(clock::day(then / 1000))
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    cell.help(clock::day(then / 1000))
}

/// Discord's signals: in words on a wide page, else one mark whose tip says
/// them.
fn signals(look: &Look, listed: &ListedMember, now: u64, in_words: bool) -> El {
    let found = words::signals(listed, now);
    let mark = || icons::draw(&icons::TRIANGLE_ALERT, 16.0, look.danger);
    if in_words {
        return row()
            .w_full()
            .gap(6.0)
            .flex_wrap()
            .items_center()
            .children(found.into_iter().map(|(signal, tip)| {
                row().gap(4.0).items_center().help(tip).child(mark()).child(
                    text(words::signal(signal))
                        .font(type_::SMALL)
                        .color(look.text),
                )
            }));
    }
    if found.is_empty() {
        return el();
    }
    let tips: Vec<String> = found.into_iter().map(|(_, tip)| tip).collect();
    row()
        .label(tips.join(". "))
        .help(tips.join("\n"))
        .child(mark())
}

/// A member's row. A press opens their profile, a right click or More their
/// menu. A phone's has room for the names, the roles and the signals; the
/// profile it opens has the dates.
pub fn view(
    w: &Window,
    listed: &ListedMember,
    roles: &Roles,
    columns: &Columns,
    ticked: bool,
    now: u64,
) -> El {
    let look = &w.look;
    let person = &listed.person;
    let user: std::rc::Rc<str> = person.id.as_str().into();
    let held = roles.held(&listed.roles);
    // Discord colours a name by its highest coloured role.
    let ink = held
        .iter()
        .find_map(|role| role.color.filter(|colour| *colour != 0))
        .map_or(look.text, |color| look.name(color, look.chat));
    let names = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(
            text(person.name.clone())
                .font(type_::NAME)
                .color(ink)
                .truncate(),
        )
        .children(person.username.as_ref().map(|username| {
            text(username.clone())
                .font(type_::SMALL)
                .color(look.secondary)
                .truncate()
        }));
    let face = Some(person.avatar.as_str()).filter(|url| !url.is_empty());
    let who = row()
        .gap(10.0)
        .items_center()
        .child(avatar(w, face, &person.name, 36.0, None, look.chat))
        .child(names);
    let (open, menu) = (user.clone(), user.clone());
    let mut line = row()
        .key(format!("server-settings/member/{user}"))
        .role("button")
        .label(person.name.as_str())
        .focusable(true)
        .w_full()
        .h(ROW)
        .px(SIDE)
        .gap(GAP)
        .items_center()
        .radius(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], look.line)
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::ShowProfile {
                user: open.to_string(),
                large: true,
            });
        })
        .on_secondary_press(move |w: &mut Window, at, tx| {
            w.felt(tx);
            w.open_person_menu(&menu, (at.x, at.y), CONTEXT_MENU);
        });
    if ticked {
        line = line.fill(look.active);
    }
    let more = user.clone();
    let more = row()
        .key(format!("server-settings/member/{user}/more"))
        .role("button")
        .label(tr("More"))
        .help(tr("More"))
        .focusable(true)
        .size(30.0, 30.0)
        .center()
        .radius(6.0)
        .hover(look.active)
        .child(icons::draw(&icons::ELLIPSIS_VERTICAL, 18.0, look.secondary))
        .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
            let at = pressed_at(w, tx);
            w.open_person_menu(&more, at, CONTEXT_MENU);
        });
    let tick = tick(
        look,
        format!("server-settings/member/{user}/tick"),
        &person.name,
        ticked,
        MemberInput::Select(user.to_string()),
    );
    if w.compact() {
        return line
            .child(tick)
            .child(who.grow(3.0).w(0.0))
            .child(
                row()
                    .grow(2.0)
                    .w(0.0)
                    .child(chips::roles(look, &held, 90.0)),
            )
            .child(signals(look, listed, now, false))
            .child(more);
    }
    let copied = user.clone();
    let mut line = line
        .child(tick)
        .child(who.w(columns.name))
        .child(date(
            look,
            columns,
            columns.joined,
            now,
            listed.joined,
            false,
        ))
        .child(date(
            look,
            columns,
            columns.created,
            now,
            words::created(&user),
            true,
        ));
    if columns.method > 0.0 {
        let (method, unknown) = words::join_method(&listed.joined_by);
        line = line.child(
            row()
                .w(columns.method)
                .gap(5.0)
                .items_center()
                .children((!unknown).then(|| icons::draw(&icons::CHAIN, 14.0, look.muted)))
                .child(
                    text(method)
                        .font(type_::SMALL)
                        .color(if unknown { look.muted } else { look.text })
                        .min_w(0.0)
                        .truncate(),
                ),
        );
    }
    line = line.child(
        row()
            .w(columns.roles)
            .child(chips::roles(look, &held, columns.roles)),
    );
    if columns.id > 0.0 {
        line = line.child(
            text(user.to_string())
                .font(type_::SMALL)
                .color(look.secondary)
                .w(columns.id)
                .truncate(),
        );
    }
    line.child(
        row()
            .w(columns.signals)
            .child(signals(look, listed, now, columns.full)),
    )
    .child(
        row()
            .w(columns.actions)
            .gap(6.0)
            .justify_end()
            .child(
                row()
                    .key(format!("server-settings/member/{user}/copy-id"))
                    .role("button")
                    .label(tr("Copy User ID"))
                    .help(tr("Copy User ID"))
                    .focusable(true)
                    .size(30.0, 30.0)
                    .center()
                    .radius(6.0)
                    .hover(look.active)
                    .child(icons::draw(&icons::ID, 18.0, look.secondary))
                    .on_press(move |_: &mut Window, tx: &mut rune::Tx| {
                        tx.copy(copied.to_string());
                    }),
            )
            .child(more),
    )
}
