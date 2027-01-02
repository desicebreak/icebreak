//! How Members words times, how someone joined and Discord's signals.

use icebreak_protocol::chat::{JoinMethod, ListedMember, MemberSignal};
use icebreak_text::i18n::{self, tr};

/// When Discord's ids start, in Unix milliseconds.
const DISCORD_EPOCH: u64 = 1_420_070_400_000;

/// When an account joined Discord, in Unix milliseconds, from its id.
pub fn created(user: &str) -> u64 {
    user.parse::<u64>()
        .map_or(0, |id| (id >> 22) + DISCORD_EPOCH)
}

pub fn ago(seconds: u64, account: bool) -> String {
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
pub fn join_method(joined: &JoinMethod) -> (String, bool) {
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

/// A signal's short name, as its filter and a wide row's label have it.
pub fn signal(signal: MemberSignal) -> &'static str {
    match signal {
        MemberSignal::UnusualDms => tr("Unusual DMs"),
        MemberSignal::TimedOut => tr("Timed out"),
        MemberSignal::Spammer => tr("Suspected spam"),
        MemberSignal::Quarantined => tr("Quarantined name"),
    }
}

/// The signals a member shows, each with what Discord says of it.
pub fn signals(listed: &ListedMember, now: u64) -> Vec<(MemberSignal, String)> {
    let mut signals = Vec::new();
    if listed.unusual_dms {
        signals.push((
            MemberSignal::UnusualDms,
            tr("Sent excessive DMs to non-friend server members in last 24 hrs").to_owned(),
        ));
    }
    if listed.timed_out_until > now {
        let left = (listed.timed_out_until - now).div_ceil(1000);
        signals.push((
            MemberSignal::TimedOut,
            i18n::fill(tr("Timed out for {}"), &[&time_left(left)]),
        ));
    }
    if listed.spammer {
        signals.push((
            MemberSignal::Spammer,
            tr("Engaged in suspected spam activity").to_owned(),
        ));
    }
    if listed.quarantined {
        signals.push((
            MemberSignal::Quarantined,
            tr("User can't talk in server until they change their member name").to_owned(),
        ));
    }
    signals
}
