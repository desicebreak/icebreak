//! Server Profile, Engagement and Boost Perks, with Discord's words: each
//! edits a draft the bar saves. A picture's button opens the system's file
//! dialog; what's chosen is read by the core and shows before it's saved.

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_app_admin::prelude::*;
use std::sync::Arc;

use icebreak_app_state::{
    AFK_TIMEOUTS, Action, BOOSTED, BoostPage, DESCRIPTION_LIMIT, EngagementPage, ProfilePage,
    SETUP_TIPS, ServerSettings, SettingsAction, SettingsChoice, SettingsToggle, WELCOME,
    WELCOME_STICKER,
};
use icebreak_model::chat::Picture;
use icebreak_protocol::chat::ServerPicture;
use icebreak_text::i18n::{self, later, tr};
use rune::{El, SurfaceFit, col, el, row, text, text_input};

use super::Drop;
use icebreak_rune_kit::form;
use icebreak_rune_kit::{
    look::type_,
    pictures::image_fit,
    widgets::{Kind, initials, small_button},
    window::Window,
};

const TIMEOUTS: [&str; 5] = [
    later("1 minute"),
    later("5 minutes"),
    later("15 minutes"),
    later("30 minutes"),
    later("1 hour"),
];

/// Engagement's switches: each system message's bit and words.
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

/// Server Profile: the name, the icon with Change and Remove, and the
/// description with how much of it is left.
pub fn profile(w: &Window, core: &ServerSettings, page: &ProfilePage) -> El {
    let look = &w.look;
    let ready = !core.saving;
    let reading = core.reading.is_some();
    let (url, new) = page.icon();
    let icon = picture_box(w, url, new, 80.0, 80.0, 40.0)
        .unwrap_or_else(|| initials(look, &page.name, 80.0));
    let mut buttons = col().gap(8.0).child(form::note(
        look,
        if reading {
            tr("Reading the picture...")
        } else {
            tr("We recommend an image of at least 512x512.")
        },
    ));
    let mut row_of = row().gap(8.0);
    if ready && !reading {
        row_of = row_of.child(small_button(
            look,
            "server-settings/icon-change",
            tr("Change Server Icon"),
            Kind::Plain,
            |w| w.pick_server_picture(ServerPicture::Icon),
        ));
    }
    if (url.is_some() || new.is_some()) && ready {
        row_of = row_of.child(small_button(
            look,
            "server-settings/icon-remove",
            tr("Remove Icon"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::RemoveServerPicture(
                    ServerPicture::Icon,
                )));
            },
        ));
    }
    buttons = buttons.child(row_of);
    let left = DESCRIPTION_LIMIT as i64 - page.description.trim().chars().count() as i64;
    let ui = &w.server_settings_ui;
    col()
        .w_full()
        .gap(20.0)
        .child(form::title(look, tr("Server Profile")))
        .child(form::note(
            look,
            tr(
                "Customize how your server appears in invite links and, if enabled, in Server Discovery and Announcement Channel messages.",
            ),
        ))
        .child(form::group([
            form::heading(look, tr("NAME")),
            form::field(
                look,
                &ui.name.edit,
                "server-settings/name",
                tr("NAME"),
                "",
                |w| &mut w.server_settings_ui.name.edit,
            ),
        ]))
        .child(form::group([
            form::heading(look, tr("ICON")),
            row().gap(16.0).items_center().child(icon).child(buttons),
        ]))
        .child(form::group([
            form::heading(look, tr("DESCRIPTION")),
            text_input(&ui.description.edit, type_::BODY)
                .key("server-settings/description")
                .label(tr("DESCRIPTION"))
                .placeholder(tr("Tell people what your server is about."), look.faint)
                .color(look.text)
                .w_full()
                .min_h(96.0)
                .padding(12.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(|w: &mut Window| &mut w.server_settings_ui.description.edit),
            text(left.to_string())
                .font(type_::SMALL)
                .color(if left < 0 { look.danger } else { look.muted }),
        ]))
}

/// Engagement: the system messages' channel and switches (which wait for a
/// channel), the default notifications, and the inactive channel with its
/// timeout (which waits for one).
pub fn engagement(w: &Window, core: &ServerSettings, page: &EngagementPage) -> El {
    let look = &w.look;
    let ready = !core.saving;
    let app = &w.client.app;
    let text_channels = app.settings_channels(&core.server, false);
    let voice_channels = app.settings_channels(&core.server, true);
    let system = channel_dropdown(
        w,
        Drop::SystemChannel,
        tr("No System Messages"),
        &text_channels,
        page.system_channel.as_deref(),
        SettingsChoice::SystemChannel,
        ready,
    );
    let sends = page.system_channel.is_some();
    let mut switches = col().w_full();
    for (bit, words) in SYSTEM_MESSAGES {
        switches = switches.child(form::switch(
            look,
            format!("server-settings/system-message/{bit}"),
            tr(words),
            None,
            page.sends(bit),
            (ready && sends).then(|| {
                form::act(SettingsToggle::SystemMessage(bit), |value| {
                    Action::Settings(SettingsAction::ToggleServerSetting(value))
                })
            }),
        ));
    }
    let afk = channel_dropdown(
        w,
        Drop::AfkChannel,
        tr("No Inactive Channel"),
        &voice_channels,
        page.afk_channel.as_deref(),
        SettingsChoice::AfkChannel,
        ready,
    );
    // Discord's default, five minutes, for a timeout it doesn't offer.
    let timeout = AFK_TIMEOUTS
        .iter()
        .position(|seconds| *seconds == page.afk_timeout)
        .unwrap_or(1);
    let timeouts = form::dropdown(
        w,
        Drop::AfkTimeout,
        TIMEOUTS.iter().map(|name| tr(name).to_owned()).collect(),
        timeout,
        AFK_TIMEOUTS
            .iter()
            .map(|seconds| {
                form::act(SettingsChoice::AfkTimeout(*seconds), |value| {
                    Action::Settings(SettingsAction::ChooseServerSetting(value))
                })
            })
            .collect(),
        ready && page.afk_channel.is_some(),
    );
    col()
        .w_full()
        .gap(20.0)
        .child(form::title(look, tr("Engagement")))
        .child(form::group([
            form::heading(look, tr("SYSTEM MESSAGES CHANNEL")),
            form::note(
                look,
                tr(
                    "This is the channel we send system event messages to. These can be turned off at any time.",
                ),
            ),
            system,
            switches,
        ]))
        .child(form::group([
            form::heading(look, tr("DEFAULT NOTIFICATION SETTINGS")),
            form::note(
                look,
                tr(
                    "This will determine whether members who have not explicitly set their notification settings receive a notification for every message sent in this server or not.",
                ),
            ),
            form::segments(
                look,
                "server-settings/notifications",
                &[tr("All Messages"), tr("Only @mentions")],
                usize::from(page.default_notifications.min(1)),
                (0..2)
                    .map(|level| form::act(SettingsChoice::Notifications(level), |value| Action::Settings(SettingsAction::ChooseServerSetting(value))))
                    .collect(),
            ),
        ]))
        .child(form::group([
            form::heading(look, tr("INACTIVE CHANNEL")),
            form::note(
                look,
                tr(
                    "Automatically move members to this channel and mute them when they have been idle for longer than the inactive timeout. This does not affect browsers.",
                ),
            ),
            row()
                .w_full()
                .gap(12.0)
                .child(col().grow(19.0).min_w(0.0).child(afk))
                .child(col().grow(13.0).min_w(0.0).child(timeouts)),
        ]))
}

/// Boost Perks: the level, the progress bar's switch, and the banner and
/// invite background, each with the level that unlocks it.
pub fn boost(w: &Window, core: &ServerSettings, page: &BoostPage) -> El {
    let look = &w.look;
    let ready = !core.saving && core.reading.is_none();
    let level = match page.original.premium_tier {
        0 => tr("No Level").to_owned(),
        tier => i18n::fill(tr("Level {}"), &[&tier]),
    };
    col()
        .w_full()
        .gap(20.0)
        .child(
            row()
                .w_full()
                .items_center()
                .child(form::title(look, tr("Boost Perks")).grow(1.0))
                .child(text(level).font(type_::NAME).color(look.muted)),
        )
        .child(form::switch(
            look,
            "server-settings/progress-bar",
            tr("Show Boost progress bar"),
            Some(tr(
                "This progress bar will display in your channel list, attached to your server name (or server banner if you have one set).",
            )),
            page.progress_bar,
            (!core.saving).then(|| form::act(SettingsToggle::ProgressBar, |value| Action::Settings(SettingsAction::ToggleServerSetting(value)))),
        ))
        .child(background(
            w,
            page,
            ServerPicture::Banner,
            2,
            tr("SERVER BANNER BACKGROUND"),
            tr("The recommended minimum size is 960x540 and recommended aspect ratio is 16:9."),
            ready,
        ))
        .child(background(
            w,
            page,
            ServerPicture::Splash,
            1,
            tr("SERVER INVITE BACKGROUND"),
            tr(
                "Servers who reach Boosting Level 1 and above get unique invite embeds with custom Server Invite Backgrounds. The recommended minimum size is 1920x1080 and recommended aspect ratio is 16:9.",
            ),
            ready,
        ))
}

/// A banner or invite background: the picture at 16 by 9 (or the level that
/// unlocks it), with Upload and Remove.
fn background(
    w: &Window,
    page: &BoostPage,
    kind: ServerPicture,
    level: u8,
    heading: &str,
    words: &str,
    ready: bool,
) -> El {
    let look = &w.look;
    let (url, new) = page.picture(kind);
    let unlocked = page.unlocked(kind);
    let shown = picture_box(w, url, new, 240.0, 135.0, 8.0).unwrap_or_else(|| {
        el().size(240.0, 135.0)
            .radius(8.0)
            .fill(look.field)
            .center()
            .child(
                text(if unlocked {
                    tr("No image").to_owned()
                } else {
                    i18n::fill(tr("Unlocks at Level {}"), &[&level])
                })
                .font(type_::SMALL)
                .color(look.muted),
            )
    });
    let key = if kind == ServerPicture::Banner {
        "banner"
    } else {
        "splash"
    };
    let mut buttons = col().gap(8.0);
    if ready && unlocked {
        buttons = buttons.child(small_button(
            look,
            format!("server-settings/{key}-upload"),
            tr("Upload Background"),
            Kind::Plain,
            move |w| w.pick_server_picture(kind),
        ));
    }
    if ready && (url.is_some() || new.is_some()) {
        buttons = buttons.child(small_button(
            look,
            format!("server-settings/{key}-remove"),
            tr("Remove Background"),
            Kind::Plain,
            move |w| w.dispatch(Action::Settings(SettingsAction::RemoveServerPicture(kind))),
        ));
    }
    form::group([
        form::heading(look, heading),
        form::note(look, words),
        row().gap(16.0).items_center().child(shown).child(buttons),
    ])
}

/// A picture chosen and read but not yet saved, or the one Discord has.
fn picture_box(
    w: &Window,
    url: Option<&str>,
    new: Option<&Arc<Picture>>,
    width: f32,
    height: f32,
    radius: f32,
) -> Option<El> {
    if let Some(picture) = new {
        return Some(
            image_fit(picture, SurfaceFit::Fill)?
                .size(width, height)
                .radius(radius),
        );
    }
    let picture = w.client.state().pictures.get(url?)?;
    Some(
        image_fit(picture, SurfaceFit::Fill)?
            .size(width, height)
            .radius(radius),
    )
}

/// A channel dropdown, `none` first.
fn channel_dropdown(
    w: &Window,
    drop: Drop,
    none: &str,
    channels: &[(String, String)],
    chosen: Option<&str>,
    choice: fn(Option<String>) -> SettingsChoice,
    enabled: bool,
) -> El {
    let labels = std::iter::once(none.to_owned())
        .chain(channels.iter().map(|(_, name)| name.clone()))
        .collect();
    let actions = std::iter::once(None)
        .chain(channels.iter().map(|(id, _)| Some(id.clone())))
        .map(|channel| {
            form::act(choice(channel), |value| {
                Action::Settings(SettingsAction::ChooseServerSetting(value))
            })
        })
        .collect();
    let index = chosen
        .and_then(|chosen| channels.iter().position(|(id, _)| id == chosen))
        .map_or(0, |index| index + 1);
    form::dropdown(w, drop, labels, index, actions, enabled)
}
