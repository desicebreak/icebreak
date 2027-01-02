//! What the timeline shows around its messages: the unread banner over
//! them, the history's edge above (Discord's welcome at a channel's start,
//! where a conversation starts, or Earlier messages), Newer messages under
//! a window of older ones, the NEW marker over the first unread message,
//! and an empty conversation's opening.
use std::collections::HashSet;

use icebreak_model::capability::Capability;

use icebreak_app_state::first_look::overflows;
use icebreak_app_state::{Action, AppState, PersonAsk, Relation, SettingsAction};
use icebreak_model::{chat::ChatMessage, network::Network};
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
use icebreak_text::{
    clock,
    i18n::{self, tr},
};
use rune::{El, col, el, row, text};

use icebreak_rune_kit::widgets::{Kind, initials, small_button};
use icebreak_rune_kit::{icons, look::type_, times, window::Window};
use icebreak_rune_plugins_ui::look::Part;

/// How tall the unread banner is; the first unread message shows under it.
pub(crate) const UNREAD_BAR: f32 = 34.0;

/// What the unread banner says: how many new messages (more when the window
/// is older ones), since when.
fn unread_label(count: usize, more: bool, first: Option<&ChatMessage>) -> String {
    let count = if more {
        format!("{count}+")
    } else {
        count.to_string()
    };
    let new = if count == "1" {
        i18n::fill(tr("{} new message"), &[&count])
    } else {
        i18n::fill(tr("{} new messages"), &[&count])
    };
    let Some(first) = first.filter(|first| first.time.contains(':')) else {
        return new;
    };
    let on = times::day(first.timestamp);
    if on.is_empty() || on == times::day(clock::now_ms() / 1000) {
        i18n::fill(tr("{0} since {1}"), &[&new, &first.time])
    } else {
        i18n::fill(tr("{0} since {1} on {2}"), &[&new, &first.time, &on])
    }
}

/// The least the header over the timeline and the composer under it take of
/// the window.
const FRAME: f32 = 107.0;

/// Until the newest message is read, Discord's banner across the top: how
/// much is new and since when, which jumps to the first on a click, and Mark
/// as read at its right end.
pub fn unread_bar(w: &Window) -> Option<El> {
    let look = &w.look;
    let state = w.client.state();
    if state.caught_up {
        return None;
    }
    let first = state.first_unread.as_deref()?;
    // Whether all that's new is in view, and so read, isn't known until the
    // timeline is there, unless it's more than a window shows.
    if w.areas.messages.place.placing(first)
        && !state
            .messages
            .iter()
            .position(|message| message.item == first)
            .is_some_and(|at| overflows(&state.messages, at, w.mobile.layout().height - FRAME))
    {
        return None;
    }
    let mut count = 0usize;
    let mut first_msg = None;
    for message in state.messages.iter().rev() {
        if !message.own {
            count += 1;
        }
        if message.item == first {
            first_msg = Some(message.as_ref());
            break;
        }
    }
    let label = match first_msg {
        Some(message) => unread_label(count, state.detached, Some(message)),
        // The divider is above what's loaded.
        None => unread_label(
            count,
            true,
            state.messages.first().map(std::ops::Deref::deref),
        ),
    };
    Some(
        row()
            .key("timeline/unread")
            .w_full()
            .h(UNREAD_BAR)
            .fill(look.accent)
            .corners([0.0, 0.0, 8.0, 8.0])
            .items_center()
            .child(
                row()
                    .key("timeline/unread/jump")
                    .role("button")
                    .label(&label)
                    .focusable(true)
                    .grow(1.0)
                    .min_w(0.0)
                    .h(UNREAD_BAR)
                    .pl(21.0)
                    .items_center()
                    .child(
                        text(label)
                            .font(type_::NAME)
                            .color(look.on_accent)
                            .truncate(),
                    )
                    .on_press(|w: &mut Window| w.dispatch(Action::JumpToUnread)),
            )
            .child(
                row()
                    .key("timeline/unread/mark")
                    .role("button")
                    .label(tr("Mark as Read"))
                    .focusable(true)
                    .h(UNREAD_BAR)
                    .px(16.0)
                    .gap(8.0)
                    .items_center()
                    .corners([0.0, 0.0, 8.0, 0.0])
                    .hover(look.lift(look.accent))
                    .child(
                        text(tr("Mark as Read"))
                            .font(type_::NAME)
                            .color(look.on_accent),
                    )
                    .child(icons::draw(&icons::MARK_READ, 18.0, look.on_accent))
                    .on_press(|w: &mut Window| {
                        if let Some(room) = w.client.state().selected.clone() {
                            w.dispatch(Action::MarkRead(room));
                        }
                    }),
            ),
    )
}

/// A local calendar boundary and the first unread marker share one rule.
pub(super) fn divider(w: &Window, message: &ChatMessage, day: bool, unread: bool) -> El {
    let look = &w.look;
    let ink = if unread { look.danger } else { look.muted };
    let rule = || {
        el().grow(1.)
            .h(1.)
            .fill(if unread { ink } else { look.line })
    };
    let mut bar = row()
        .w_full()
        .h(24.)
        .pl(16.)
        .pr(14.)
        .items_center()
        .child(rule());
    if day {
        bar = bar
            .child(
                text(times::day(message.timestamp))
                    .key(format!("timeline/day/{}", message.item))
                    .font(rune::TextStyle::new(12., 600.))
                    .color(ink)
                    .mx(4.),
            )
            .child(rule());
    }
    if unread {
        // Discord's tag comes to a point where the line ends in it.
        bar = bar.child(
            el().key("timeline/new")
                .px(4.)
                .h(13.)
                .corners([0., 3., 3., 0.])
                .fill(look.danger)
                .center()
                .child(icons::draw(&icons::NOTICE_NOTCH, 13., look.danger).absolute(-6.5, 0.))
                .child(text(tr("NEW")).font(type_::SMALL).color(look.on_danger)),
        );
    }
    bar
}

/// Earlier messages, or with `newer` Newer messages, as a pill that loads
/// them: loading, or failed and offering a retry.
fn edge_button(w: &Window, key: &str, newer: bool, loading: bool, failed: bool) -> El {
    let look = &w.look;
    let words = if loading {
        if newer {
            tr("Loading newer messages...")
        } else {
            tr("Loading earlier messages...")
        }
    } else if failed {
        if newer {
            tr("Couldn't load newer messages. Retry")
        } else {
            tr("Couldn't load earlier messages. Retry")
        }
    } else if newer {
        tr("Newer messages")
    } else {
        tr("Earlier messages")
    };
    let enabled = !loading && !w.client.state().preview;
    let ink = if failed { look.danger } else { look.secondary };
    let mut pill = row()
        .key(key)
        .role("button")
        .label(words)
        .h(32.0)
        .px(14.0)
        .center()
        .radius(16.0)
        .fill(look.raised)
        .child(text(words).font(type_::ROW).color(ink));
    if enabled {
        pill = pill
            .focusable(true)
            .hover(look.active)
            .on_press(move |w: &mut Window| {
                w.dispatch(if newer {
                    Action::Later
                } else {
                    Action::Earlier
                });
            });
    }
    row().w_full().justify_center().py(8.0).child(pill)
}

/// The history's edge above the first message: Discord's welcome at a
/// server channel's start, a line where another conversation starts, else
/// the Earlier messages button.
pub fn history_edge(w: &Window) -> El {
    let state = w.client.state();
    if !state.history_start {
        return edge_button(
            w,
            "timeline/earlier",
            false,
            state.loading_history,
            state.history_failed,
        );
    }
    let look = &w.look;
    let room = state.selected_room();
    let name = room.map(|room| room.name.clone()).unwrap_or_default();
    if let Some(welcome) = welcome(w, &name) {
        return welcome;
    }
    let words = if room.is_some_and(|room| room.direct) {
        i18n::fill(
            tr("This is the beginning of your messages with {}."),
            &[&name],
        )
    } else if room.is_some_and(|room| room.parent.is_some()) {
        i18n::fill(tr("This is the start of the {} thread."), &[&name])
    } else {
        i18n::fill(tr("This is the start of #{}."), &[&name])
    };
    row().w_full().justify_center().py(3.0).child(
        text(words)
            .font(rune::TextStyle::new(14.0, 400.0))
            .color(look.muted),
    )
}

/// Newer messages under a window of older ones.
pub fn newer_edge(w: &Window) -> Option<El> {
    let state = w.client.state();
    (state.detached).then(|| {
        edge_button(
            w,
            "timeline/newer",
            true,
            state.loading_later,
            state.later_failed,
        )
    })
}

/// Discord's welcome at the start of a server channel's history, and a
/// one-to-one DM's opening with the other person.
fn welcome(w: &Window, name: &str) -> Option<El> {
    if w.plugin_hides(Part::TimelineIntro) {
        return None;
    }
    let look = &w.look;
    let state = w.client.state();
    let room = state.selected_room()?;
    if room.network != Network::Discord {
        return None;
    }
    if room.direct && room.person.is_some() && room.capabilities.contains(Capability::DmCalls) {
        return Some(direct_welcome(w, name));
    }
    if room.direct || room.voice || room.parent.is_some() {
        return None;
    }
    let icebreak_app_state::Navigation::Server(id) = &state.navigation else {
        return None;
    };
    let server = state.servers.iter().find(|server| &server.id == id);
    let first = !room.forum
        && server.is_some_and(|server| {
            let Some(pos) = server
                .channels
                .iter()
                .position(|channel| channel == &room.id)
            else {
                return false;
            };
            if pos == 0 {
                return true;
            }
            let earlier: HashSet<&str> =
                server.channels[..pos].iter().map(String::as_str).collect();
            !state.rooms.iter().any(|candidate| {
                earlier.contains(candidate.id.as_str())
                    && !candidate.voice
                    && candidate.parent.is_none()
                    && !candidate.forum
            })
        });
    let mut block = col()
        .key("timeline/welcome")
        .w_full()
        .items_center()
        .px(16.0)
        .pt(32.0)
        .pb(12.0)
        .gap(6.0);
    match server {
        Some(server) if first => {
            let title = rune::TextStyle {
                line_height: 40.0,
                ..rune::TextStyle::new(30., 500.)
            };
            block = block
                .gap(0.)
                .child(
                    text(tr("Welcome to"))
                        .key("timeline/welcome-title")
                        .font(title)
                        .color(look.text),
                )
                .child(
                    text(&server.name)
                        .key("timeline/welcome-server")
                        .font(title)
                        .color(look.text)
                        .wrap(),
                )
                .child(
                    text(tr("This is the beginning of this server."))
                        .mt(9.)
                        .font(rune::TextStyle::new(13., 400.))
                        .color(look.secondary)
                        .wrap(),
                );
        }
        _ => {
            block = block
                .child(
                    el().size(68.0, 68.0)
                        .radius(34.0)
                        .fill(look.field)
                        .center()
                        .child(text("#").font(type_::HERO).color(look.text)),
                )
                .child(
                    text(i18n::fill(tr("Welcome to #{}!"), &[&name]))
                        .font(type_::HERO)
                        .color(look.text),
                )
                .child(
                    text(i18n::fill(
                        tr("This is the start of the #{} channel."),
                        &[&name],
                    ))
                    .font(type_::ROW)
                    .color(look.secondary),
                );
        }
    }
    Some(block)
}

/// A one-to-one DM's opening, as Discord's: the other person's avatar and
/// name, what this is, and what to do about them: Add Friend, Accept or
/// Ignore their request, Remove Friend, Block, or Unblock.
fn direct_welcome(w: &Window, name: &str) -> El {
    let look = &w.look;
    let state = w.client.state();
    let room = state.selected_room();
    let face = w
        .icon(room.and_then(|room| room.avatar.as_deref()), 80.0, 40.0)
        .unwrap_or_else(|| initials(look, name, 80.0));
    let mut block = col()
        .key("timeline/welcome")
        .w_full()
        .px(16.0)
        .pt(16.0)
        .pb(12.0)
        .gap(8.0)
        .child(face)
        .child(text(name.to_owned()).font(type_::HERO).color(look.text))
        .child(
            text(i18n::fill(
                tr("This is the beginning of your messages with {}."),
                &[&name],
            ))
            .font(type_::ROW)
            .color(look.secondary)
            .wrap(),
        );
    if let Some(person) = room.and_then(|room| room.person.clone()) {
        block = block.child(relation_buttons(w, state, &person));
    }
    block
}

fn relation_buttons(w: &Window, state: &AppState, person: &str) -> El {
    let look = &w.look;
    let user = || person.to_owned();
    let mut actions = row().gap(8.0).items_center();
    let ask = |ask: PersonAsk| {
        let user = user();
        move |w: &mut Window| {
            w.dispatch(Action::Settings(SettingsAction::AskPerson {
                user: user.clone(),
                ask,
                location: "ContextMenu",
            }));
        }
    };
    if state.is_blocked(person) {
        let user = user();
        return actions.child(small_button(
            look,
            "welcome/unblock",
            tr("Unblock"),
            Kind::Plain,
            move |w| {
                w.dispatch(Action::Settings(SettingsAction::ChangeRelationship {
                    user: user.clone(),
                    change: icebreak_protocol::chat::RelationshipChange::Unblock,
                    location: "ContextMenu",
                }));
            },
        ));
    }
    match state.relation(person) {
        Relation::Stranger => {
            let user = user();
            actions = actions.child(small_button(
                look,
                "welcome/add-friend",
                tr("Add Friend"),
                Kind::Primary,
                move |w| w.dispatch(Action::Befriend(user.clone())),
            ));
        }
        Relation::Incoming => {
            let (accept, ignore) = (user(), user());
            actions = actions
                .child(small_button(
                    look,
                    "welcome/accept",
                    tr("Accept Request"),
                    Kind::Primary,
                    move |w| w.dispatch(Action::Befriend(accept.clone())),
                ))
                .child(small_button(
                    look,
                    "welcome/ignore",
                    tr("Ignore Request"),
                    Kind::Plain,
                    move |w| w.dispatch(Action::RemoveFriendRequest(ignore.clone())),
                ));
        }
        Relation::Outgoing => {
            actions = actions.child(
                text(tr("Friend Request Sent"))
                    .font(type_::SMALL)
                    .color(look.muted),
            );
        }
        Relation::Friend => {
            actions = actions.child(small_button(
                look,
                "welcome/remove-friend",
                tr("Remove Friend"),
                Kind::Plain,
                ask(PersonAsk::Unfriend),
            ));
        }
        Relation::Bot | Relation::Me => {}
    }
    actions.child(small_button(
        look,
        "welcome/block",
        tr("Block"),
        Kind::Plain,
        ask(PersonAsk::Block),
    ))
}

/// An empty conversation's opening. One whose messages aren't here yet shows
/// nothing: what was on screen stays until they are, where it can.
pub fn conversation_start(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    if !state.room_ready {
        return el().key("timeline/start");
    }
    let room = state.selected_room();
    let name = room.map(|room| room.name.clone()).unwrap_or_default();
    let direct = room.is_some_and(|room| room.direct);
    let thread = room.is_some_and(|room| room.parent.is_some());
    let title = if direct || thread {
        name.clone()
    } else {
        i18n::fill(tr("Welcome to #{}"), &[&name])
    };
    let words = if direct {
        i18n::fill(
            tr("This is the beginning of your messages with {}."),
            &[&name],
        )
    } else if thread {
        i18n::fill(
            tr("This is the start of the {} thread. No messages here yet."),
            &[&name],
        )
    } else {
        i18n::fill(
            tr("This is the start of #{}. No messages here yet."),
            &[&name],
        )
    };
    col()
        .key("timeline/start")
        .w_full()
        .padding(24.0)
        .gap(8.0)
        .child(text(title).font(type_::HERO).color(look.text))
        .child(text(words).font(type_::BODY).color(look.secondary).wrap())
}
