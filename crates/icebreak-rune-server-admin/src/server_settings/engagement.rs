//! Engagement, with Discord's words: the system messages, the Activity Feed,
//! the default notifications, the inactive channel and the server's widget,
//! side by side where the window has room. Each edits the draft the bar
//! saves.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    AFK_TIMEOUTS, Action, BOOSTED, EngagementPage, SETUP_TIPS, ServerSettings, SettingsAction,
    SettingsChoice, SettingsToggle, WELCOME, WELCOME_STICKER,
};
use icebreak_text::i18n::{later, tr};
use rune::{El, col, row, text};

use super::Drop;
use icebreak_rune_kit::{form, look::type_, sheet, window::Window};

mod widget;

const TIMEOUTS: [&str; 5] = [
    later("1 minute"),
    later("5 minutes"),
    later("15 minutes"),
    later("30 minutes"),
    later("1 hour"),
];

/// The system messages' switches: each one's bit and words.
const SYSTEM_MESSAGES: [(u64, &str); 4] = [
    (
        WELCOME,
        later("Send a random welcome message when someone joins this server."),
    ),
    (
        WELCOME_STICKER,
        later("Prompt members to reply to welcome messages with a sticker."),
    ),
    (
        BOOSTED,
        later("Send a message when someone boosts this server."),
    ),
    (SETUP_TIPS, later("Send helpful tips for server setup.")),
];

/// The room between two columns, and the narrowest one is.
const BETWEEN: f32 = 56.0;
const NARROWEST: f32 = 380.0;
/// The widest a column is: past it, a switch is far from its words.
const WIDEST: f32 = 760.0;

/// Which groups each column holds, by their place on the page, for `room`
/// points: in order down one, and then the next.
fn columns(room: f32) -> &'static [&'static [usize]] {
    match ((room + BETWEEN) / (NARROWEST + BETWEEN)) as usize {
        0 | 1 => &[&[0, 1, 2, 3, 4]],
        2 | 3 => &[&[0, 1], &[2, 3, 4]],
        4 | 5 => &[&[0], &[1, 2], &[3, 4]],
        _ => &[&[0], &[1, 2], &[3], &[4]],
    }
}

pub(super) fn engagement(w: &Window, core: &ServerSettings, page: &EngagementPage) -> El {
    let mut groups = [
        Some(system_messages(w, core, page)),
        Some(activity_feed(w, core, page)),
        Some(notifications(w, page)),
        Some(inactive(w, core, page)),
        page.widget
            .as_ref()
            .map(|widget| widget::server_widget(w, core, page, widget)),
    ];
    let across = columns(sheet::wide_room(w)).iter().map(|held| {
        col()
            .grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
            .max_w(WIDEST)
            .gap(36.0)
            .children(held.iter().filter_map(|at| groups[*at].take()))
    });
    row().w_full().gap(BETWEEN).items_start().children(across)
}

/// A group's name over what it's about.
fn titled(w: &Window, title: &str, words: &str, parts: impl IntoIterator<Item = El>) -> El {
    let look = &w.look;
    col()
        .w_full()
        .gap(12.0)
        .child(form::group([
            text(title.to_owned())
                .font(type_::TITLE)
                .color(look.text)
                .w_full()
                .wrap(),
            form::note(look, words),
        ]))
        .children(parts)
}

fn toggle(toggle: SettingsToggle) -> form::Press {
    form::act(toggle, |value| {
        Action::Settings(SettingsAction::ToggleServerSetting(value))
    })
}

fn choice(choice: SettingsChoice) -> form::Press {
    form::act(choice, |value| {
        Action::Settings(SettingsAction::ChooseServerSetting(value))
    })
}

/// The system messages' channel, and their switches, which wait for one.
fn system_messages(w: &Window, core: &ServerSettings, page: &EngagementPage) -> El {
    let look = &w.look;
    let ready = !core.saving;
    let channels = w.client.app.settings_channels(&core.server, false);
    let sends = page.system_channel.is_some();
    let switches = SYSTEM_MESSAGES.map(|(bit, words)| {
        form::switch(
            look,
            format!("server-settings/system-message/{bit}"),
            tr(words),
            None,
            page.sends(bit),
            (ready && sends).then(|| toggle(SettingsToggle::SystemMessage(bit))),
        )
    });
    titled(
        w,
        tr("System Messages"),
        tr("Configure system event messages sent to your server."),
        [
            form::heading(look, tr("System messages channel")),
            channel_dropdown(
                w,
                Drop::SystemChannel,
                tr("No System Messages"),
                &channels,
                page.system_channel.as_deref(),
                SettingsChoice::SystemChannel,
                ready,
            ),
            form::note(
                look,
                tr("This is the channel we send system event messages to."),
            ),
            col().w_full().children(switches),
        ],
    )
}

fn activity_feed(w: &Window, core: &ServerSettings, page: &EngagementPage) -> El {
    // A server that never chose: what it then does is Discord's to say.
    let unset = page.activity_feed.is_none();
    titled(
        w,
        tr("Activity Feed Settings"),
        tr("Shows a feed of activity from games and connected apps in this server."),
        [form::switch(
            &w.look,
            "server-settings/activity-feed",
            tr("Display Activity Feed in this server"),
            unset.then(|| tr("Never set here, so Discord decides until you choose.")),
            page.activity_feed != Some(false),
            (!core.saving).then(|| toggle(SettingsToggle::ActivityFeed)),
        )],
    )
}

fn notifications(w: &Window, page: &EngagementPage) -> El {
    titled(
        w,
        tr("Default notification settings"),
        tr(
            "This will determine whether members who have not explicitly set their notification settings receive a notification for every message sent in this server or not.",
        ),
        [
            form::segments(
                w,
                "server-settings/notifications",
                &[tr("All Messages"), tr("Only @mentions")],
                usize::from(page.default_notifications.min(1)),
                (0..2)
                    .map(|level| choice(SettingsChoice::Notifications(level)))
                    .collect(),
            ),
            form::note(
                &w.look,
                tr("We highly recommend setting this to only @mentions for a Community Server."),
            ),
        ],
    )
}

/// The inactive channel, and its timeout, which waits for one.
fn inactive(w: &Window, core: &ServerSettings, page: &EngagementPage) -> El {
    let look = &w.look;
    let ready = !core.saving;
    let channels = w.client.app.settings_channels(&core.server, true);
    // Discord's default, five minutes, for a timeout it doesn't offer.
    let timeout = AFK_TIMEOUTS
        .iter()
        .position(|seconds| *seconds == page.afk_timeout)
        .unwrap_or(1);
    let half = |title: &str, list: El| {
        col()
            .grow(1.0)
            .flex_basis(0.0)
            .min_w(0.0)
            .gap(8.0)
            .child(form::heading(look, title))
            .child(list)
    };
    let channel = channel_dropdown(
        w,
        Drop::AfkChannel,
        tr("No Inactive Channel"),
        &channels,
        page.afk_channel.as_deref(),
        SettingsChoice::AfkChannel,
        ready,
    );
    let timeouts = form::dropdown(
        w,
        Drop::AfkTimeout,
        TIMEOUTS.iter().map(|name| tr(name).to_owned()).collect(),
        timeout,
        AFK_TIMEOUTS
            .iter()
            .map(|seconds| choice(SettingsChoice::AfkTimeout(*seconds)))
            .collect(),
        ready && page.afk_channel.is_some(),
    );
    titled(
        w,
        tr("Inactive Members"),
        tr(
            "Automatically move members to this channel and mute them when they have been idle for longer than the inactive timeout. This does not affect browsers.",
        ),
        [row()
            .w_full()
            .gap(12.0)
            .items_start()
            .child(half(tr("Inactive channel"), channel))
            .child(half(tr("Inactive timeout"), timeouts))],
    )
}

/// A channel dropdown, `none` first.
fn channel_dropdown(
    w: &Window,
    drop: Drop,
    none: &str,
    channels: &[(String, String)],
    chosen: Option<&str>,
    take: fn(Option<String>) -> SettingsChoice,
    enabled: bool,
) -> El {
    let labels = std::iter::once(none.to_owned())
        .chain(channels.iter().map(|(_, name)| name.clone()))
        .collect();
    let actions = std::iter::once(None)
        .chain(channels.iter().map(|(id, _)| Some(id.clone())))
        .map(|channel| choice(take(channel)))
        .collect();
    let index = chosen
        .and_then(|chosen| channels.iter().position(|(id, _)| id == chosen))
        .map_or(0, |index| index + 1);
    form::dropdown(w, drop, labels, index, actions, enabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_width_shows_each_group_once() {
        for room in [300.0, 898.0, 1538.0, 2160.0, 3058.0] {
            let mut shown: Vec<_> = columns(room).iter().copied().flatten().copied().collect();
            shown.sort_unstable();
            assert_eq!(shown, [0, 1, 2, 3, 4], "{room}");
        }
        assert_eq!(columns(3058.0).len(), 4);
        assert_eq!(columns(898.0).len(), 2);
    }
}
