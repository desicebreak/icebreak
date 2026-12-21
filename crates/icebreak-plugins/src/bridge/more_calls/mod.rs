//! Application calls grouped under [`AppCall::More`](super::messages::AppCall::More).
//! Each defines its permission, gesture and reply requirements here.

use super::helpers::parsed;

use icebreak_plugin_api::call::{self, HostCall, HostReturn};

use icebreak_plugin_api::capability::Capability;

mod more_call;
mod parse_2;

pub use more_call::*;
pub(super) use parse_2::*;

/// A call with a validated payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MoreCall {
    /// `messages.suppress_embeds`: hide a message's embeds for everyone, or
    /// show them again, as Discord's own X on an embed does.
    SuppressEmbeds {
        room: String,
        message: String,
        suppress: bool,
    },
    /// `discord.unfurl`: the embeds Discord would make for links, answered
    /// later.
    Unfurl {
        urls: Vec<String>,
    },
    /// `voice.set_person_volume`: how loud someone sounds, 0 to 400 percent.
    SetPersonVolume {
        person: String,
        stream: bool,
        percent: u16,
    },
    /// `voice.person_volume`: how loud someone sounds now.
    PersonVolume {
        person: String,
        stream: bool,
    },
    /// `discord.reaction_users`: who reacted with one emoji.
    ReactionUsers {
        room: String,
        message: String,
        emoji: String,
        burst: bool,
        after: Option<String>,
        limit: u32,
    },
    /// `rooms.overwrites`: a channel's overwrites and the account's access.
    Overwrites {
        room: String,
    },
    /// `rooms.hidden`: the channels of a server the account can't see.
    HiddenRooms {
        server: String,
    },
    /// `relationships.add`: befriend someone by id or username.
    Befriend {
        person: Option<String>,
        username: Option<String>,
    },
    /// `relationships.remove`: unfriend, or ignore or cancel a request.
    Unfriend {
        person: String,
    },
    /// `friends.invites`, `friends.invite_create`, `friends.invites_revoke`.
    FriendInvites,
    FriendInviteCreate,
    FriendInvitesRevoke,
    /// `channels.create`, with Discord's own body for it.
    ChannelCreate {
        server: String,
        body: serde_json::Value,
    },
    /// `channels.delete`.
    ChannelDelete {
        room: String,
    },
    /// `invites.create`.
    InviteCreate {
        room: String,
        max_age: u32,
        max_uses: u32,
        temporary: bool,
    },
    /// `invites.get`.
    InviteGet {
        code: String,
    },
    /// `servers.set_invites_disabled`.
    InvitesDisabled {
        server: String,
        disabled: bool,
    },
    /// `voice.set_camera`.
    Camera {
        on: bool,
    },
    /// `voice.go_live`: a resolution's name and frames a second, or the
    /// person's last; what to share and its sound, or the last picked.
    GoLive {
        resolution: Option<String>,
        fps: Option<u32>,
        source: Option<call::ShareSource>,
        audio: Option<String>,
    },
    /// `voice.stop_live`.
    StopLive,
    /// `messages.pin`: pin a message to its channel, or unpin it.
    Pin {
        room: String,
        message: String,
        pinned: bool,
    },
    /// `composer.reply_ping`: the reply bar's @ in a room.
    ComposerReplyPing(call::ComposerReplyPing),
    /// `people.platforms`: where people are signed in, the ids bare.
    PeoplePlatforms(call::PeoplePlatforms),
    /// `ui.link_options`: how links open while the plugin runs.
    UiLinkOptions(call::UiLinkOptions),
    /// `voice.decline`: the ringing room to decline.
    VoiceDecline(call::VoiceDecline),
    /// `voice.ignore_call`: a room whose calls stay quiet here, or not.
    VoiceIgnoreCall(call::VoiceIgnoreCall),
    /// `ui.open_page`: one of Icebreak's pages, checked to be one.
    UiOpenPage(call::UiOpenPage),
    /// `privacy.request`: the plugin's say in streamer mode, its reason cut
    /// to [`call::PrivacyRequest::REASON`] characters.
    PrivacyRequest(call::PrivacyRequest),
    /// `privacy.state`: streamer mode as it is.
    PrivacyState(call::PrivacyState),
    /// `ui.hide_parts`: the parts to hide, by id, at most 64; the
    /// application checks the ids.
    UiHideParts(call::UiHideParts),
    /// `ui.set_colors`: colours by token, at most 64; the application checks
    /// the tokens and values.
    UiSetColors(call::UiSetColors),
    /// `ui.colors`: the person's theme's colours.
    UiColors(call::UiColors),
    /// `presence.idle_options`: when idle shows and whether it stays, the
    /// minutes within a day.
    PresenceIdleOptions(call::PresenceIdleOptions),
    /// `presence.wake`: an idle the plugin kept lets go.
    PresenceWake(call::PresenceWake),
    /// `ui.set_tabs`: the plugin's tab strip, checked (ids, lengths, the
    /// closed lists); the application reads the rooms it names.
    UiSetTabs(call::UiSetTabs),
    /// `ui.clear_tabs`.
    UiClearTabs(call::UiClearTabs),
    /// `ui.set_column`: the plugin's column by the rail, checked.
    UiSetColumn(call::UiSetColumn),
    /// `ui.clear_column`.
    UiClearColumn(call::UiClearColumn),
    /// `ui.open_folder`: a folder of the rail to open or close.
    UiOpenFolder(call::UiOpenFolder),
    /// `voice.soundboard_play`: a soundboard sound into the call, its id and
    /// its server's bare.
    VoiceSoundboardPlay(call::VoiceSoundboardPlay),
    /// `audio.play_builtin`: one of the app's sounds, its `sound` already the
    /// event of `SOUND_EVENTS` it names.
    AudioPlayBuiltin(call::AudioPlayBuiltin),
    /// `ui.focus_beside`: where typing goes, checked to be one of three.
    UiFocusBeside(call::UiFocusBeside),
    /// `ui.mark_beside`: the split's dot, on or off.
    UiMarkBeside(call::UiMarkBeside),
    /// `ui.fold_panes`: each pane's fold, its widths and times in range.
    UiFoldPanes(call::UiFoldPanes),
    /// `ui.pin_pane`: a pane, checked to be one, pinned or not.
    UiPinPane(call::UiPinPane),
}

/// The host a link names, in lowercase, as a manifest's `network` list is
/// matched: `http` or `https`, no user name before it, no port after it.
/// `None` for a link whose host isn't plain (a user name, an address in
/// brackets), which no listed host matches.
fn link_host(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains(['@', '[', ']', '\\']) {
        return None;
    }
    let host = authority.split(':').next()?;
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// Why `discord.unfurl` may not ask about one of `urls` through the hosts the
/// manifest lists, or `None` when it may: `network` declared and every link's
/// host on the manifest's `network` list, as `http.fetch` reaches. Discord's
/// servers fetch each link as the account, so a link is a request out with
/// whatever its address carries.
pub(super) fn unlisted_link<'a>(
    permissions: &icebreak_plugin_api::capability::Permissions,
    mut urls: impl Iterator<Item = &'a str>,
) -> Option<String> {
    if !permissions.allows(Capability::Network) {
        return Some(
            "`discord.unfurl` has Discord's servers open the links as you, so it needs \
             `network` and the links' hosts in the manifest's `network` list, as `http.fetch` \
             does, or `net.any`"
                .to_owned(),
        );
    }
    urls.find_map(|url| {
        let listed = link_host(url).is_some_and(|host| {
            permissions
                .network
                .iter()
                .any(|pattern| pattern.matches(&host))
        });
        (!listed).then(|| {
            format!(
                "`{url}` isn't on a host this plugin's manifest lists in `network`; \
                 `discord.unfurl` reaches the listed hosts, as `http.fetch` does, or any \
                 host with `net.any`"
            )
        })
    })
}

/// One of a strip's tabs or bookmarks, checked: an id of its own, words on
/// one line, a known icon or picture address, a colour that is one.
fn check_tab(tab: &call::TabView, kind: &str, seen: &mut Vec<String>) -> Result<(), String> {
    if tab.id.is_empty() || tab.id.len() > call::TabView::ID_BYTES {
        return Err(format!(
            "a {kind}'s id is 1 to {} bytes",
            call::TabView::ID_BYTES
        ));
    }
    if seen.contains(&tab.id) {
        return Err(format!("two {kind}s share the id `{}`", tab.id));
    }
    seen.push(tab.id.clone());
    if tab.label.chars().count() > call::TabView::LABEL_CHARS {
        return Err(format!(
            "a {kind}'s label is at most {} characters",
            call::TabView::LABEL_CHARS
        ));
    }
    icebreak_plugin_api::text::check(&tab.label)
        .map_err(|why| format!("a {kind}'s label: {why}"))?;
    if let Some(tooltip) = &tab.tooltip {
        if tooltip.chars().count() > call::TabView::TOOLTIP_CHARS {
            return Err(format!(
                "a {kind}'s tooltip is at most {} characters",
                call::TabView::TOOLTIP_CHARS
            ));
        }
        icebreak_plugin_api::text::check(tooltip)
            .map_err(|why| format!("a {kind}'s tooltip: {why}"))?;
    }
    if let Some(icon) = &tab.icon
        && !icon.starts_with("https://")
        && !icebreak_plugins_ui::ui::ICONS.contains(&icon.as_str())
    {
        return Err(format!(
            "a {kind}'s icon is one of the kit's icons or an https address, not `{icon}`"
        ));
    }
    icebreak_plugin_api::text::check_colour(&format!("a {kind}'s colour"), tab.colour.as_deref())?;
    if tab.label.trim().is_empty() && tab.room.is_none() && tab.icon.is_none() {
        return Err(format!("a {kind} needs a label, a room or an icon"));
    }
    Ok(())
}

/// A whole strip, checked.
fn check_tabs(asked: &call::UiSetTabs) -> Result<(), String> {
    if asked.tabs.len() > call::UiSetTabs::MOST {
        return Err(format!(
            "a strip holds at most {} tabs",
            call::UiSetTabs::MOST
        ));
    }
    if asked.bookmarks.len() > call::UiSetTabs::MOST {
        return Err(format!(
            "a strip holds at most {} bookmarks",
            call::UiSetTabs::MOST
        ));
    }
    let mut seen = Vec::new();
    for tab in &asked.tabs {
        check_tab(tab, "tab", &mut seen)?;
    }
    let mut seen = Vec::new();
    for bookmark in &asked.bookmarks {
        check_tab(bookmark, "bookmark", &mut seen)?;
    }
    if asked.tabs.iter().filter(|tab| tab.active).count() > 1 {
        return Err("one tab is active at a time".to_owned());
    }
    if let Some(position) = &asked.position
        && !call::UiSetTabs::POSITIONS.contains(&position.as_str())
    {
        return Err(format!(
            "the strip's position is one of {}, not `{position}`",
            call::UiSetTabs::POSITIONS.join(", ")
        ));
    }
    if let Some(numbers) = &asked.numbers
        && !call::UiSetTabs::NUMBERS.contains(&numbers.as_str())
    {
        return Err(format!(
            "the tab numbers go one of {}, not `{numbers}`",
            call::UiSetTabs::NUMBERS.join(", ")
        ));
    }
    if let Some(percent) = asked.width_percent
        && !call::UiSetTabs::WIDTH_PERCENT.contains(&percent)
    {
        return Err(format!(
            "a tab's width is {} to {} percent",
            call::UiSetTabs::WIDTH_PERCENT.start(),
            call::UiSetTabs::WIDTH_PERCENT.end()
        ));
    }
    Ok(())
}

/// A whole column, checked: known kinds, an id where the kind needs one,
/// short words, a known icon or picture address.
fn check_column(asked: &call::UiSetColumn) -> Result<(), String> {
    if asked.items.len() > call::UiSetColumn::MOST {
        return Err(format!(
            "a column holds at most {} entries",
            call::UiSetColumn::MOST
        ));
    }
    for item in &asked.items {
        if !call::ColumnItem::KINDS.contains(&item.kind.as_str()) {
            return Err(format!(
                "an entry's kind is one of {}, not `{}`",
                call::ColumnItem::KINDS.join(", "),
                item.kind
            ));
        }
        let id = item.id.as_deref().unwrap_or_default();
        if item.kind != "divider" && (id.is_empty() || id.len() > call::ColumnItem::ID_BYTES) {
            return Err(format!(
                "a {} entry's id is 1 to {} bytes",
                item.kind,
                call::ColumnItem::ID_BYTES
            ));
        }
        if let Some(label) = &item.label {
            if label.chars().count() > call::ColumnItem::LABEL_CHARS {
                return Err(format!(
                    "an entry's label is at most {} characters",
                    call::ColumnItem::LABEL_CHARS
                ));
            }
            icebreak_plugin_api::text::check(label)
                .map_err(|why| format!("an entry's label: {why}"))?;
        }
        if let Some(badge) = &item.badge
            && badge.chars().count() > call::ColumnItem::BADGE_CHARS
        {
            return Err(format!(
                "an entry's badge is at most {} characters",
                call::ColumnItem::BADGE_CHARS
            ));
        }
        if let Some(tooltip) = &item.tooltip {
            if tooltip.chars().count() > call::ColumnItem::TOOLTIP_CHARS {
                return Err(format!(
                    "an entry's tooltip is at most {} characters",
                    call::ColumnItem::TOOLTIP_CHARS
                ));
            }
            icebreak_plugin_api::text::check(tooltip)
                .map_err(|why| format!("an entry's tooltip: {why}"))?;
        }
        if let Some(icon) = &item.icon
            && !icon.starts_with("https://")
            && !icebreak_plugins_ui::ui::ICONS.contains(&icon.as_str())
        {
            return Err(format!(
                "an entry's icon is one of the kit's icons or an https address, not `{icon}`"
            ));
        }
        icebreak_plugin_api::text::check_colour("an entry's colour", item.colour.as_deref())?;
        if item.kind == "item" && item.label.as_deref().unwrap_or_default().trim().is_empty() {
            return Err("an item entry needs a label".to_owned());
        }
    }
    Ok(())
}
