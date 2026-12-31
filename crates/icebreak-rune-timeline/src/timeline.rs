//! The open conversation's messages, newest at the foot, virtualized: only
//! the rows in view and a few beyond are built, and the list follows the
//! newest while it's scrolled to the end (docs/client/timeline.md). A
//! message from the one who wrote the message before, within a few minutes,
//! sits under it without their name again.

use icebreak_rune_kit::times::WindowTimes;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::surfaces::WindowPluginsLookSurfaces4;
use std::sync::Arc;

use icebreak_app_state::Action;
use icebreak_model::chat::ChatMessage;
use icebreak_text::i18n::tr;
use rune::{El, GrowthSpec, ScrollSpec, TextStyle, col, el, row, text};

use super::{message_cards, message_extras, reply_line, timeline_edges, timeline_place};
use icebreak_rune_kit::widgets::initials;
use icebreak_rune_kit::window::Window;
use icebreak_rune_plugins_ui::look::Sized;

pub(super) const AVATAR: f32 = 40.0;
pub(super) const GUTTER: f32 = 16.0;
/// The room Discord keeps right of the messages for the scrollbar.
pub(super) const SCROLLBAR: f32 = 16.0;

pub fn view(w: &Window) -> El {
    let state = w.client.state();
    let messages = &state.messages;
    let mut stack = col().key("timeline/top").w_full();
    stack = if messages.is_empty() {
        stack.child(timeline_edges::conversation_start(w))
    } else {
        stack
            .child(el().h(16.0))
            .child(timeline_edges::history_edge(w))
    };
    let room = state.selected_room();
    let room_markup = room.map_or(icebreak_model::network::Markup::MatrixHtml, |room| {
        room.network.info().markup
    });
    let op = message_extras::post_author_in(state, room).map(str::to_owned);
    let rows = col()
        .key("timeline/rows")
        .w_full()
        .growth(GrowthSpec::default())
        .virtual_rows(
            messages.len(),
            48.0,
            |w: &Window, index| {
                w.client
                    .state()
                    .messages
                    .get(index)
                    .map_or("".into(), |message| message.item.as_str().into())
            },
            move |w: &Window, index| {
                let messages = &w.client.state().messages;
                let state = w.client.state();
                let ends = Ends {
                    start: state.history_start,
                    unread: state.first_unread.as_deref(),
                };
                row_at(w, messages, index, &ends, room_markup, op.as_deref())
            },
        )
        .on_visible_rows(Window::timeline_visible);
    let mut timeline = col()
        .key("timeline")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .pr(if w.compact() { 0.0 } else { SCROLLBAR })
        .scroll(ScrollSpec { stick_bottom: true })
        .on_selection_change(
            |w: &mut Window, change: &rune::SelectionChange, _: &mut rune::Tx| {
                let words = change
                    .selection()
                    .map(|selection| selection.text())
                    .filter(|words| !words.is_empty());
                if w.areas.messages.selected.as_deref() != words {
                    w.areas.messages.selected = words.map(str::to_owned);
                }
            },
        )
        .child(el().grow(1.0).min_h(0.0))
        .child(stack)
        .child(rows);
    if let Some(newer) = timeline_edges::newer_edge(w) {
        timeline = timeline.child(newer);
    }
    // The pill over the end of a window of older messages covers none of them.
    let end = if state.detached {
        super::present_pill::ROOM
    } else {
        8.0
    };
    let timeline = timeline_place::follow(timeline.child(el().h(end)));
    let timeline = super::message_keys::follow_press(w, timeline);
    // The bar and the pill are over the messages, which stay where they are as
    // those come and go.
    let view = col()
        .key("timeline/under-bar")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(timeline);
    let unread =
        timeline_edges::unread_bar(w).map(|bar| bar.pin(Some(0.0), Some(0.0), Some(0.0), None));
    let present = state.detached.then(|| super::present_pill::view(w));
    view.children(unread).children(present)
}

/// Where a list of messages starts, and the first unread one of it.
pub(super) struct Ends<'a> {
    pub start: bool,
    pub unread: Option<&'a str>,
}

/// Message `index` of `messages`, under the day it starts or the line above
/// the first unread one: a row of the open conversation, and of the thread
/// beside it.
pub(super) fn row_at(
    w: &Window,
    messages: &[Arc<ChatMessage>],
    index: usize,
    ends: &Ends<'_>,
    markup: icebreak_model::network::Markup,
    op: Option<&str>,
) -> El {
    let Some(message) = messages.get(index) else {
        return el();
    };
    let before = index.checked_sub(1).and_then(|i| messages.get(i));
    let day = message.timestamp != 0
        && before.map_or(ends.start, |prev| {
            prev.timestamp != 0
                && prev.timestamp / 900 != message.timestamp / 900
                && icebreak_text::clock::date(prev.timestamp)
                    != icebreak_text::clock::date(message.timestamp)
        });
    let unread = ends.unread == Some(message.item.as_str());
    let joined = !day && !unread && before.is_some_and(|prev| joins(prev, message));
    let content = message_row(w, message, joined, day || unread, markup, op);
    if day || unread {
        col()
            .w_full()
            .child(timeline_edges::divider(w, message, day, unread))
            .child(content)
    } else {
        content
    }
}

/// Whether `message` sits under `before` without its sender's name again.
fn joins(before: &ChatMessage, message: &ChatMessage) -> bool {
    !before.deleted
        && !before.blocked
        && !before.ignored
        && icebreak_model::chat::continues_group(before, message)
}

fn message_row(
    w: &Window,
    message: &Arc<ChatMessage>,
    joined: bool,
    divided: bool,
    room_markup: icebreak_model::network::Markup,
    op: Option<&str>,
) -> El {
    let look = &w.look;
    if message.blocked || message.ignored {
        let key = format!("hidden/{}", message.item);
        if !w.revealed.contains(&key) {
            return message_extras::hidden(w, message, key, joined);
        }
    }
    let body_ink = if message.deleted {
        look.muted
    } else {
        look.text
    };
    if let Some(notice) = &message.notice
        && !message.deleted
    {
        let words = icebreak_rune_kit::chrome::notice::view(w, message, notice);
        // A thread started here has its card under the words.
        return match &message.thread {
            Some(thread) => col().w_full().child(words).child(
                row()
                    .w_full()
                    .pl(GUTTER + AVATAR + GUTTER)
                    .pr(GUTTER)
                    .pb(4.0)
                    .child(message_cards::thread(w, thread, true)),
            ),
            None => words,
        };
    }
    let compact = w.prefs.message_display_compact;
    let mut body = col().grow(1.0).shrink().min_w(0.0).gap(0.0);
    if !joined {
        let name_ink = message
            .color
            .map_or(look.text, |color| look.name(color, look.chat));
        let mut head = row().gap(8.0).items_center();
        // Compact display's avatar, at the text's size, before the name.
        if compact && w.prefs.display_compact_avatars() {
            head = head.child(author_face(w, message, w.look.size.body().size.round()));
        }
        let name = text(message.author.clone())
            .font(w.look.size.name())
            .color(name_ink)
            .truncate();
        head = head.child(if message.sender.is_empty() {
            name
        } else {
            let user = message.sender.clone();
            row()
                .key(format!("author-name/{}", message.item))
                .role("button")
                .label(&message.author)
                .shrink()
                .min_w(0.0)
                .on_press(move |w: &mut Window| show_author(w, &user))
                .child(name.shrink().min_w(0.0))
        });
        if let Some(tag) = &message.tag {
            head = head.child(icebreak_rune_kit::chrome::tag_card::chip(
                w,
                &message.item,
                tag,
            ));
        }
        // OP gives way to the APP tag, as in Discord's client.
        if !message.bot && op.is_some_and(|op| op == message.sender) {
            head = head.child(
                el().px(4.0).radius(4.0).fill(look.accent).child(
                    text(tr("OP"))
                        .font(w.look.size.small())
                        .color(look.on_accent),
                ),
            );
        }
        if message.bot || message.webhook {
            head = head.child(
                el().px(4.0).radius(4.0).fill(look.accent).child(
                    text(tr("APP"))
                        .font(w.look.size.small())
                        .color(look.on_accent),
                ),
            );
        }
        body = body.child(
            head.child(
                text(w.sent_time(message))
                    .font(w.look.size.small())
                    .color(look.faint),
            ),
        );
    }
    // Compact keeps this and the quote in the body; the cozy layout draws
    // them above.
    if let Some(used) = message.used.as_ref().filter(|_| compact) {
        body = body.child(
            row()
                .gap(4.0)
                .items_center()
                .children(reply_line::used_words(w, used)),
        );
    }
    // What was forwarded goes beside a bar of its own, under the name.
    let over = message
        .forwarded
        .then(|| std::mem::replace(&mut body, col().w_full()));
    if let Some(reply) = message.reply.as_ref().filter(|_| compact) {
        body = body.child(
            text(format!("↪ {}: {}", reply.author, reply.body))
                .font(w.look.size.small())
                .color(look.muted)
                .truncate(),
        );
    }
    if w.editing.as_ref() == Some(&message.item) {
        body = body.child(super::actions::editor(w));
    } else if !message.body.is_empty() {
        let content = icebreak_rune_kit::markdown::view(w, message, room_markup, body_ink);
        // A fenced block has its own fold control. Clipping it again at
        // message level can put that control outside the clickable area.
        let standalone_code = w.prefs.collapse_long()
            && message.formatted
            && icebreak_rune_kit::markdown::extras(w)
            && message
                .body
                .trim()
                .strip_prefix("```")
                .and_then(|s| s.strip_suffix("```"))
                .is_some_and(|s| !s.contains("```") && s.lines().nth(16).is_some());
        body = body.child(if standalone_code {
            content
        } else {
            super::fold::body(w, &message.item, content)
        });
    }
    if message.flags & message_extras::LOADING != 0 {
        body = body.child(message_extras::thinking(w, message));
    }
    let previews = w.prefs.link_previews;
    if !message.deleted {
        if previews {
            for card in message_cards::invites(w, message.own, &message.body) {
                body = body.child(card);
            }
        }
        for (index, file) in message.attachments.iter().enumerate() {
            if matches!(
                file.placement,
                icebreak_model::chat::Placement::Message | icebreak_model::chat::Placement::Sticker
            ) {
                body = body.child(super::attachment::view(w, &message.item, index, file));
            }
        }
        if previews {
            if message.embeds.len() <= 1 || message.attachments.is_empty() {
                for (index, embed) in message.embeds.iter().enumerate() {
                    body = body.child(super::embed::view(w, message, index, embed));
                }
            } else {
                let grouped =
                    super::embed::group_attachments(&message.attachments, message.embeds.len());
                for (index, embed) in message.embeds.iter().enumerate() {
                    let (files, thumbnail) = &grouped[index];
                    body = body.child(super::embed::view_grouped(
                        w, message, index, embed, files, *thumbnail,
                    ));
                }
            }
        } else if let Some(hidden) = super::embed::hidden_card(message) {
            body = body.child(text(hidden).font(w.look.size.body()).color(look.muted));
        }
    }
    // Its text ends with it otherwise.
    if message.edited && message.body.is_empty() {
        body = body.child(
            text(tr("(edited)"))
                .font(w.look.size.small())
                .color(look.faint),
        );
    }
    if let Some(voice) = &message.voice {
        body = body.child(icebreak_rune_calls::voice_message::view(w, message, voice));
    }
    if let Some(poll) = &message.poll {
        body = body.child(icebreak_rune_kit::poll::view(w, message, poll));
    }
    if let Some(cards) = super::interactions::message_cards(w, message) {
        body = body.child(cards);
    }
    if let Some(over) = over {
        let origin = message.forward_origin.as_ref();
        body = over.child(super::message_forward::view(w, &message.item, origin, body));
    }
    if let Some(extra) = icebreak_rune_plugins_ui::plugin_message(w, &message.item) {
        body = body.child(extra);
    }
    if !message.reactions.is_empty() {
        let mut chips = row().w_full().flex_wrap().gap(6.0).py(4.0);
        let emoji_pictures = (message.reactions.len() > 2 && message.emoji.len() > 2).then(|| {
            let mut map = std::collections::HashMap::with_capacity(message.emoji.len());
            for emoji in &message.emoji {
                map.entry(emoji.text.as_str())
                    .or_insert(emoji.picture.as_str());
            }
            map
        });
        for reaction in &message.reactions {
            // One of your own keeps its tint under the pointer.
            let (ground, hovered) = if reaction.mine {
                (look.accent.alpha(0.2), look.accent.alpha(0.3))
            } else {
                (look.raised, look.hover)
            };
            let picture = match &emoji_pictures {
                Some(map) => map.get(reaction.key.as_str()).copied(),
                None => message
                    .emoji
                    .iter()
                    .find(|emoji| emoji.text == reaction.key)
                    .map(|emoji| emoji.picture.as_str()),
            };
            let face = picture
                .and_then(|picture| w.icon(Some(picture), 20.0, 2.0))
                .unwrap_or_else(|| {
                    text(reaction_label(&reaction.key))
                        .font(w.look.size.body())
                        .color(look.text)
                });
            let mut chip = row()
                .h(30.0)
                .px(10.0)
                .gap(8.0)
                .items_center()
                .radius(8.0)
                .fill(ground)
                .child(face)
                .child(
                    text(reaction.count.to_string())
                        .font(w.look.size.scaled(TextStyle::new(14.0, 600.0)))
                        .color(look.secondary),
                );
            if message.can_react && !message.deleted {
                let item = message.item.clone();
                let key = reaction.key.clone();
                chip = chip
                    .key(format!("reaction/{item}/{key}"))
                    .role("button")
                    .label(reaction_label(&key))
                    .focusable(true)
                    .hover(hovered)
                    .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
                        w.felt(tx);
                        w.areas.messages.quick_cache = None;
                        w.dispatch(Action::React {
                            item: item.clone(),
                            key: key.clone(),
                        });
                    });
            }
            let chip = icebreak_rune_kit::motion::pop(w.plugin_emoji_chip(chip, &reaction.key));
            chips = chips.child(super::reaction_tip::on_chip(
                w,
                chip,
                &message.item,
                &reaction.key,
            ));
        }
        if !message.deleted && super::actions::can_add_reaction(w, message) {
            use icebreak_rune_composer::picker::{PickerTarget, WindowPicker2};
            use icebreak_rune_kit::icons;
            let item = message.item.clone();
            chips = chips.child(
                icons::ghost_button(
                    look,
                    format!("reaction-add/{item}"),
                    &icons::SMILE_PLUS,
                    tr("Add Reaction"),
                    (30., 20.),
                    look.secondary,
                    Some(move |w: &mut Window| {
                        w.open_emoji_picker_for(PickerTarget::React(item.clone()));
                    }),
                )
                .w(32.)
                .fill(look.raised)
                .hover(look.active),
            );
        }
        body = body.child(chips);
    }
    if let Some(delivery) = message_extras::delivery(w, message) {
        body = body.child(delivery);
    }
    if message.flags & message_extras::EPHEMERAL != 0 {
        body = body.child(message_extras::ephemeral(w, message));
    }
    if let Some(thread) = &message.thread {
        body = body.child(message_cards::thread(w, thread, false));
    }
    let lead = if compact {
        el().w(0.0)
    } else if joined {
        el().w(AVATAR)
    } else {
        // Discord sets the avatar a little under the name line's top.
        author_face(w, message, AVATAR).mt(2.0)
    };
    // Space Between Message Groups: 16 px in Default, none in Compact until chosen.
    // A plugin sets the gap between two messages, and between groups.
    let between = w
        .plugin_size(Sized::MessageGap)
        .map_or(2.0, |gap| gap / 2.0);
    let top_pad = if divided {
        w.plugin_size(Sized::GroupGap).unwrap_or(8.)
    } else if joined {
        between
    } else {
        w.plugin_size(Sized::GroupGap)
            .unwrap_or_else(|| f32::from(w.prefs.group_spacing()) + between + 1.0)
    };
    let above = match (&message.reply, &message.used) {
        _ if compact => None,
        (Some(reply), _) => Some(reply_line::view(w, message, reply)),
        (None, Some(used)) => Some(reply_line::used(w, message, used)),
        (None, None) => None,
    };
    let right = if w.compact() { GUTTER } else { 40.0 };
    // The gap over a group stays outside the row, so the pointer's highlight
    // starts just above the name, as Discord's does.
    let mut container = row()
        .key("message")
        .w_full()
        .pl(GUTTER)
        .pr(right)
        .pt(between + above.as_ref().map_or(0.0, |_| reply_line::SPACE))
        .pb(between)
        .gap(if compact { 0.0 } else { GUTTER })
        .hover(look.row_hover)
        .child(lead);
    if let Some(above) = above {
        container = container.child(above.pin(Some(GUTTER), Some(between), Some(right), None));
    }
    let container = timeline_place::tinted(w, &message.item, container);
    let container = super::message_keys::light(w, &message.item, container);
    let row = super::actions::message(w, message, body, container);
    let gap = top_pad - between;
    if gap > 0.0 {
        col().w_full().pt(gap).child(row)
    } else {
        row
    }
}

/// The author's avatar, or their initial, `side` across; it opens their
/// profile when the message has a sender to show.
fn author_face(w: &Window, message: &ChatMessage, side: f32) -> El {
    let face = w
        .icon(message.avatar.as_deref(), side, side / 2.0)
        .unwrap_or_else(|| initials(&w.look, &message.author, side));
    if message.sender.is_empty() {
        return face;
    }
    let user = message.sender.clone();
    face.key(format!("author/{}", message.item))
        .role("button")
        .label(&message.author)
        .focusable(true)
        .on_press(move |w: &mut Window| show_author(w, &user))
}

fn show_author(w: &mut Window, user: &str) {
    w.dispatch(Action::ShowProfile {
        user: user.to_owned(),
        large: false,
    });
}

/// A reaction's emoji, or a custom emoji's name until its picture is
/// ported (`name:id`).
fn reaction_label(key: &str) -> String {
    match key.split_once(':') {
        Some((name, _)) => format!(":{name}:"),
        None => key.to_owned(),
    }
}
