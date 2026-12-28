//! What the header's buttons open: the bell's mute and levels under it, and
//! the dialog for adding friends to a DM or group.

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, MUTE_TIMES, PlaceAction};
use icebreak_model::chat::{Muting, NotificationChange, NotifyLevel};
use icebreak_rune_kit::{icons, mobile};
use icebreak_text::i18n::{self, tr};
use rune::{Align, El, ScrollSpec, Side, col, el, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, avatar};
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

const BELL_WIDTH: f32 = 260.0;

fn level_name(level: NotifyLevel) -> &'static str {
    match level {
        NotifyLevel::All => tr("All messages"),
        NotifyLevel::Mentions => tr("Only @mentions"),
        NotifyLevel::Nothing => tr("Nothing"),
    }
}

/// How long a mute lasts, as its row says it.
fn mute_time(muting: Muting) -> String {
    match muting {
        Muting::Minutes(15) => tr("For 15 minutes").into(),
        Muting::Minutes(60) => tr("For 1 hour").into(),
        Muting::Minutes(minutes) if minutes % 60 == 0 => {
            i18n::fill(tr("For {} hours"), &[&(minutes / 60)])
        }
        Muting::Minutes(minutes) => i18n::fill(tr("For {} minutes"), &[&minutes]),
        Muting::Always | Muting::Off => tr("Until I turn it back on").into(),
    }
}

/// One line of the bell's popover.
fn line(
    w: &Window,
    key: String,
    label: String,
    note: Option<String>,
    checked: bool,
    change: NotificationChange,
) -> El {
    let look = &w.look;
    let room = w.client.state().selected.clone().unwrap_or_default();
    let mut words = col().grow(1.0).min_w(0.0).child(
        text(label.clone())
            .font(if w.compact() {
                type_::ROW
            } else {
                type_::CONTEXT
            })
            .color(look.text)
            .truncate(),
    );
    if let Some(note) = note {
        words = words.child(text(note).font(type_::SMALL).color(look.muted).truncate());
    }
    row()
        .key(key)
        .role("menuitem")
        .label(label)
        .focusable(true)
        .w_full()
        .min_h(w.tap(0.0))
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .items_center()
        .radius(4.0)
        .hover(look.hover)
        .child(words)
        .child(
            el().size(16.0, 16.0)
                .children((checked).then(|| icons::draw(&icons::CHECK, 16.0, look.accent))),
        )
        .on_press(move |w: &mut Window| {
            w.areas.messages.bell = false;
            w.dispatch(Action::Place(PlaceAction::ChangeNotifications {
                place: room.clone(),
                change,
            }));
        })
}

/// The bell's popover: mute (for a time) or unmute the room, and which
/// messages notify, under the bell; on a phone in a sheet from the bottom.
pub fn bell(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let Some(room) = state.selected.as_deref() else {
        return el();
    };
    let Some(settings) = w.client.app.notifications(room) else {
        return el();
    };
    let post = state
        .selected_room()
        .and_then(|room| room.parent.as_deref())
        .and_then(|parent| state.rooms.iter().find(|listed| listed.id == parent))
        .is_some_and(|parent| parent.forum);
    let mut list = col()
        .key("notify/menu")
        .padding(if w.compact() { 8.0 } else { 6.0 })
        .gap(2.0);
    if settings.muted {
        let label = if post {
            tr("Unmute post")
        } else {
            tr("Unmute channel")
        };
        list = list.child(line(
            w,
            "notify/unmute".into(),
            label.into(),
            None,
            false,
            NotificationChange::Mute(Muting::Off),
        ));
    } else {
        let label = if post {
            tr("Mute post")
        } else {
            tr("Mute channel")
        };
        list = list.child(
            text(label)
                .font(type_::SMALL)
                .color(look.muted)
                .px(8.0)
                .py(4.0),
        );
        for muting in MUTE_TIMES {
            list = list.child(line(
                w,
                format!("notify/mute/{muting:?}"),
                mute_time(muting),
                None,
                false,
                NotificationChange::Mute(muting),
            ));
        }
    }
    list = list.child(el().w_full().h(1.0).my(4.0).fill(look.line));
    let in_category = w.client.app.category_of(room).is_some();
    for level in [
        None,
        Some(NotifyLevel::All),
        Some(NotifyLevel::Mentions),
        Some(NotifyLevel::Nothing),
    ] {
        let (label, note) = match level {
            None if in_category => (
                tr("Use category default"),
                Some(level_name(settings.inherited)),
            ),
            None => (
                tr("Use server default"),
                Some(level_name(settings.inherited)),
            ),
            Some(level) => (level_name(level), None),
        };
        list = list.child(line(
            w,
            format!("notify/level/{level:?}"),
            label.into(),
            note.map(str::to_owned),
            settings.level == level,
            NotificationChange::Level(level),
        ));
    }
    if w.compact() {
        return mobile::bottom_sheet(w, "notify/sheet", list.w_full(), |w| {
            w.areas.messages.bell = false;
        });
    }
    let list = list
        .w(BELL_WIDTH)
        .radius(8.0)
        .fill(look.sidebar)
        .border(1.0, look.line);
    icebreak_rune_kit::motion::layer(
        el().w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .child(
                el().key("notify/backdrop")
                    .w_full()
                    .h_full()
                    .absolute(0.0, 0.0)
                    .on_press(|w: &mut Window| w.areas.messages.bell = false),
            )
            .child(
                icebreak_rune_kit::motion::popover(list, Side::Bottom, Align::End).anchored_fit(
                    "notify/toggle",
                    Side::Bottom,
                    Align::End,
                    4.0,
                ),
            ),
    )
}

/// The dialog for choosing friends to add to a DM or group.
pub fn people(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let Some(picker) = state.add_people.as_ref() else {
        return el();
    };
    let room = state.group_room();
    let chosen = picker.chosen.len();
    let left = room.saturating_sub(chosen);
    let detail = match left {
        0 => tr("This group has no room for more.").to_owned(),
        left => i18n::trn(
            "You can add {n} more friend.",
            "You can add {n} more friends.",
            left,
        ),
    };
    let header = row()
        .w_full()
        .items_center()
        .child(
            text(tr("Select Friends"))
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0),
        )
        .child(icons::icon_button(
            look,
            "people/close",
            &icons::X,
            tr("Close"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Place(PlaceAction::CloseAddPeople));
            },
        ));
    let field = text_input(&w.areas.messages.people, type_::ROW)
        .key("people/query")
        .label(tr("Type the name of a friend"))
        .placeholder(tr("Type the name of a friend"), look.faint)
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(36.0)
        .px(10.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.areas.messages.people)
        .on_submit(|w: &mut Window, _| {
            let ready = w
                .client
                .state()
                .add_people
                .as_ref()
                .is_some_and(|picker| !picker.chosen.is_empty() && !picker.adding);
            if ready {
                w.dispatch(Action::Place(PlaceAction::AddPeople));
            }
        });
    let friends = state.addable_friends();
    let mut list = col().w_full().gap(2.0);
    for friend in &friends {
        let ticked = picker.chosen.contains(&friend.id);
        let can = !picker.adding && (ticked || chosen < room);
        let id = friend.id.clone();
        let mut line = row()
            .key(format!("people/friend/{}", friend.id))
            .role("checkbox")
            .label(&friend.name)
            .focusable(can)
            .w_full()
            .px(8.0)
            .h(44.0)
            .gap(12.0)
            .items_center()
            .radius(6.0)
            .child(avatar(
                w,
                friend.avatar.as_deref(),
                &friend.name,
                32.0,
                friend.presence,
                look.sidebar,
            ))
            .child(
                text(friend.name.clone())
                    .font(type_::NAME)
                    .color(if can || ticked { look.text } else { look.faint })
                    .grow(1.0)
                    .truncate(),
            )
            .child(icons::checkbox(look, ticked));
        if can {
            line = line.hover(look.hover).on_press(move |w: &mut Window| {
                w.dispatch(Action::Place(PlaceAction::ChoosePerson(id.clone())));
            });
        }
        list = list.child(line);
    }
    if friends.is_empty() {
        let words = if picker.query.is_empty() {
            tr("All your friends are here already.")
        } else {
            tr("No friends match.")
        };
        list = list.child(
            text(words)
                .font(type_::ROW)
                .color(look.muted)
                .px(8.0)
                .py(8.0),
        );
    }
    let label = if picker.adding {
        tr("Adding...")
    } else if state.one_to_one().is_some() {
        tr("Create Group DM")
    } else {
        tr("Add to Group")
    };
    let go = (chosen > 0 && !picker.adding).then_some(
        (|w: &mut Window| w.dispatch(Action::Place(PlaceAction::AddPeople))) as fn(&mut Window),
    );
    let mut modal = icebreak_rune_kit::widgets::modal_card(w, "people/modal", 420.0, 480.0)
        .gap(10.0)
        .child(header)
        .child(text(detail).font(type_::SMALL).color(look.muted))
        .child(field)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        );
    if let Some(error) = &picker.error {
        modal = modal.child(icebreak_rune_kit::form::error(look, error));
    }
    modal = modal.child(icebreak_rune_kit::widgets::button(
        look,
        "people/add-go",
        label,
        Kind::Primary,
        go,
    ));
    icebreak_rune_kit::motion::layer(
        el().w_full()
            .h_full()
            .absolute(0.0, 0.0)
            .child(
                el().key("people/backdrop")
                    .w_full()
                    .h_full()
                    .absolute(0.0, 0.0)
                    .fill(rgb(0x000000).alpha(0.55))
                    .on_press(|w: &mut Window| {
                        w.dispatch(Action::Place(PlaceAction::CloseAddPeople));
                    }),
            )
            .child(
                el().w_full()
                    .h_full()
                    .center()
                    .child(icebreak_rune_kit::motion::dialog(modal)),
            ),
    )
}
