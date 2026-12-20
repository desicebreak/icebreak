//! The cards under a message: the Discord invite it links, as Discord's
//! client shows it, and the thread it started.

use icebreak_core::{
    application::{Action, InlineInvite},
    chat::ThreadLink,
    emoji::card::grouped,
    i18n::{self, tr},
};
use rune::{El, col, el, row, text};

use super::kit::{Kind, small_button};
use crate::{look::type_, window::Window};

const INVITE_WIDTH: f32 = 432.0;
const THREAD_WIDTH: f32 = 480.0;
/// Before this thread (by its snowflake, July 2022), Discord counted a
/// thread's messages only up to 50.
const COUNTED_TO_50: u64 = 992_549_565_104_128_000;

/// The cards of the invites `body` links, once looked up; none while link
/// previews are off. `own` words them as sent rather than received.
pub fn invites(w: &Window, own: bool, body: &str) -> Vec<El> {
    if !w.prefs.link_previews {
        return Vec::new();
    }
    icebreak_core::discord::invite_codes(body)
        .iter()
        .filter_map(|code| invite(w, own, code))
        .collect()
}

/// The invite codes of `body` the core hasn't looked up yet.
pub fn unresolved(w: &Window, body: &str) -> Vec<String> {
    if !w.prefs.link_previews {
        return Vec::new();
    }
    let known = &w.client.state().inline_invites;
    icebreak_core::discord::invite_codes(body)
        .into_iter()
        .filter(|code| !known.contains_key(code))
        .collect()
}

/// An invite card: Resolving Invite while it's looked up, the server it's
/// to with Join (Joined in a server this account is in), or Invalid
/// Invite. None for an invite to a friend or a group DM.
fn invite(w: &Window, own: bool, code: &str) -> Option<El> {
    let look = &w.look;
    let square = |inside: El| {
        el().size(48.0, 48.0)
            .radius(12.0)
            .fill(look.raised)
            .center()
            .child(inside)
    };
    let (heading, body) = match w.client.state().inline_invites.get(code)? {
        InlineInvite::NotAServer => return None,
        InlineInvite::Loading => (
            tr("RESOLVING INVITE"),
            row()
                .gap(12.0)
                .items_center()
                .child(square(el()))
                .child(el().w(160.0).h(16.0).radius(8.0).fill(look.raised)),
        ),
        InlineInvite::Invalid => {
            // Discord's client words it by who sent the invite.
            let (heading, ask) = if own {
                (
                    tr("YOU SENT AN INVITE, BUT"),
                    tr("Try sending a new invite"),
                )
            } else {
                (tr("YOU'VE BEEN INVITED, BUT"), tr("Ask for a new invite"))
            };
            (
                heading,
                row()
                    .gap(12.0)
                    .items_center()
                    .child(square(text("🔗").font(type_::TITLE).color(look.muted)))
                    .child(
                        col()
                            .gap(2.0)
                            .child(
                                text(tr("Invalid Invite"))
                                    .font(type_::NAME)
                                    .color(look.text),
                            )
                            .child(text(ask).font(type_::SMALL).color(look.muted)),
                    ),
            )
        }
        InlineInvite::Valid(preview) => {
            let member = w
                .client
                .state()
                .servers
                .iter()
                .any(|server| server.id == preview.server);
            let icon = w
                .icon(preview.icon.as_deref(), 48.0, 12.0)
                .unwrap_or_else(|| square(text(initials_of(&preview.name)).color(look.text)));
            let count = |words: String| text(words).font(type_::SMALL).color(look.muted);
            // Discord's client counts a server of five or more members, or
            // with someone online, and names the channel of a smaller one.
            let online = preview.online.filter(|&online| online > 0);
            let mut detail = row().gap(10.0).items_center();
            if online.is_some() || preview.members.is_some_and(|members| members >= 5) {
                if let Some(online) = online {
                    detail = detail.child(count(i18n::fill(tr("{} Online"), &[&grouped(online)])));
                }
                if let Some(members) = preview.members {
                    let noun = if members == 1 {
                        tr("{} Member")
                    } else {
                        tr("{} Members")
                    };
                    detail = detail.child(count(i18n::fill(noun, &[&grouped(members)])));
                }
            } else if !preview.channel.is_empty() {
                detail = detail.child(count(if preview.voice {
                    preview.channel.clone()
                } else {
                    format!("#{}", preview.channel)
                }));
            }
            let accept = code.to_owned();
            let join = small_button(
                look,
                format!("invite/accept/{code}"),
                if member { tr("Joined") } else { tr("Join") },
                Kind::Primary,
                move |w| w.dispatch(Action::AcceptInlineInvite(accept.clone())),
            );
            let heading = if own {
                tr("YOU SENT AN INVITE TO JOIN A SERVER")
            } else {
                tr("YOU'VE BEEN INVITED TO JOIN A SERVER")
            };
            (
                heading,
                row()
                    .gap(12.0)
                    .items_center()
                    .child(icon)
                    .child(
                        col()
                            .grow(1.0)
                            .shrink()
                            .min_w(0.0)
                            .gap(3.0)
                            .child(
                                text(preview.name.clone())
                                    .font(type_::NAME)
                                    .color(look.text)
                                    .truncate(),
                            )
                            .child(detail),
                    )
                    .child(join),
            )
        }
    };
    Some(
        col()
            .key(format!("invite/{code}"))
            .mt(4.0)
            .w_full()
            .max_w(INVITE_WIDTH)
            .padding(14.0)
            .gap(10.0)
            .radius(8.0)
            .fill(look.sidebar)
            .border(1.0, look.line)
            .child(text(heading).font(type_::HEADING).color(look.muted))
            .child(body),
    )
}

fn initials_of(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect::<String>()
        .to_uppercase()
}

/// The card under a message that leads to a thread, as Discord's client
/// draws it: the thread's name and how many messages it has, its newest
/// message under them with how long ago the thread was active.
pub fn thread(w: &Window, thread: &ThreadLink, notice: bool) -> El {
    let look = &w.look;
    let id = icebreak_core::discord::parse_room(&thread.room)
        .and_then(|(_, id)| id.parse().ok())
        .unwrap_or(u64::MAX);
    let room = thread.room.clone();
    let mut card = col()
        .key(format!("thread/link/{}", thread.room))
        .role("button")
        .label(&thread.name)
        .focusable(true)
        .mt(if notice { 0.0 } else { 8.0 })
        .max_w(THREAD_WIDTH)
        .px(10.0)
        .py(8.0)
        .gap(2.0)
        .radius(4.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .hover(look.hover)
        .on_press(move |w: &mut Window| w.dispatch(Action::OpenAside(room.clone())))
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(
                    text(thread.name.clone())
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(
                    text(count(thread.messages, id))
                        .font(type_::NAME)
                        .color(look.accent),
                ),
        );
    let none = |words: &'static str| text(words).font(type_::SMALL).color(look.text);
    let mut bottom = row().gap(4.0).items_center();
    match &thread.recent {
        _ if thread.archived => {
            bottom = bottom.child(none(tr("There are no recent messages in this thread.")));
        }
        _ if thread.messages.unwrap_or_default() == 0 => {
            bottom = bottom.child(none(tr("There are no messages in this thread yet.")));
        }
        None => bottom = bottom.child(none(tr("There are no recent messages in this thread."))),
        Some(recent) => {
            bottom = bottom
                .child(
                    text(recent.author.name.clone())
                        .font(type_::SMALL)
                        .color(look.secondary),
                )
                .child(
                    text(recent.text.clone())
                        .font(type_::SMALL)
                        .color(look.text)
                        .truncate(),
                );
        }
    }
    if !thread.archived && thread.messages.unwrap_or_default() > 0 {
        bottom = bottom.child(
            text(ago(thread.active_ms, icebreak_core::clock::now_ms()))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    card = card.child(bottom);
    card
}

/// A thread's count on its card, as Discord's client words it: "See
/// Thread" before any message, and "50+" for an old thread Discord stopped
/// counting.
fn count(messages: Option<u64>, id: u64) -> String {
    let words = match messages.unwrap_or_default() {
        0 => tr("See Thread").to_owned(),
        50.. if id <= COUNTED_TO_50 => tr("50+ Messages").to_owned(),
        100_000.. => tr("100k+ Messages").to_owned(),
        count => i18n::trn("{n} Message", "{n} Messages", count as usize),
    };
    format!("{words} \u{203a}")
}

/// How long ago a thread was last active, as its card says it: "1m ago"
/// for anything under two minutes, the date past a year of 30-day months.
fn ago(at_ms: u64, now_ms: u64) -> String {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    const DAY: u64 = 24 * HOUR;
    let seconds = now_ms.saturating_sub(at_ms) / 1000;
    match seconds {
        0..MINUTE => tr("1m ago").into(),
        MINUTE..HOUR => i18n::fill(tr("{}m ago"), &[&(seconds / MINUTE)]),
        HOUR..DAY => i18n::fill(tr("{}h ago"), &[&(seconds / HOUR)]),
        _ if seconds < 30 * DAY => i18n::fill(tr("{}d ago"), &[&(seconds / DAY)]),
        _ if seconds < 360 * DAY => tr(">30d ago").into(),
        _ => icebreak_core::clock::day(at_ms / 1000),
    }
}

impl Window {
    /// Asks the core to look up the invites that messages `range` of the
    /// open conversation link, for their cards.
    pub(crate) fn resolve_invites(&mut self, range: std::ops::Range<usize>) {
        let messages = &self.client.state().messages;
        let end = range.end.min(messages.len());
        let codes: Vec<String> = messages[range.start.min(end)..end]
            .iter()
            .filter(|message| !message.deleted)
            .flat_map(|message| unresolved(self, &message.body))
            .collect();
        for code in codes {
            self.dispatch(Action::ResolveInlineInvite(code));
        }
    }
}
