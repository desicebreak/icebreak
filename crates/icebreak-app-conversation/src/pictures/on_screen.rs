//! The pictures the rows on screen use, and the emoji around them.

use super::*;
use icebreak_model::chat::ServerTag;
/// Where the messages on screen are in `timeline`: from the first to the
/// last of `visible`, the items the timeline said show; none before it said,
/// or once they've gone.
pub(crate) fn visible_range(
    timeline: &[Arc<ChatMessage>],
    visible: &[String],
) -> Option<std::ops::RangeInclusive<usize>> {
    let (first, last) = visible.first().zip(visible.last())?;
    let first = timeline.iter().position(|message| &message.item == first)?;
    let last = timeline.iter().position(|message| &message.item == last)?;
    (first <= last).then_some(first..=last)
}

/// The server icons and avatars on screen: the rail, the first DMs listed,
/// the people in the listed voice channels, the call, `timeline` and the
/// member list, profiles and people to start a DM with, with the server tags
/// and role icons by their names. Without `list_avatars`, it leaves out
/// those the UI's virtualized rows ask for; without `rooms`, the people in
/// the rooms in scope, which take going through every room.
pub(super) fn pictures_on_screen<'a>(
    state: &'a AppState,
    timeline: &'a [Arc<ChatMessage>],
    list_avatars: bool,
    rooms: bool,
) -> impl Iterator<Item = &'a str> {
    let cosmetics = state.cosmetics;
    state
        .servers
        .iter()
        .filter(move |_| list_avatars)
        .filter_map(|server| server.icon.as_deref())
        .chain(state.discord().avatar.as_deref())
        // The accounts the switcher lists.
        .chain(
            state
                .discord()
                .saved
                .iter()
                .filter_map(|account| account.avatar.as_deref()),
        )
        .chain(cosmetics.decoration(state.discord().decoration.as_deref()))
        .chain(state.discord().profile.iter().flat_map(move |profile| {
            cosmetics
                .background(profile.banner.as_deref())
                .into_iter()
                .chain(tag_badge(cosmetics, &profile.tag))
                .chain(
                    cosmetics
                        .badges(&profile.badges)
                        .into_iter()
                        .flatten()
                        .map(|badge| badge.icon.as_str()),
                )
        }))
        .chain(
            state
                .discord()
                .nameplate
                .as_ref()
                .filter(|_| !state.hide_nameplates)
                .map(|plate| &*plate.picture),
        )
        .chain(
            list_avatars
                .then(|| state.scoped_rooms())
                .into_iter()
                .flatten()
                .flat_map(move |room| {
                    let group = room.group_avatars.as_ref();
                    [
                        room.avatar.as_deref(),
                        group.map(|pair| pair[0].avatar.as_str()),
                        group.map(|pair| pair[1].avatar.as_str()),
                        cosmetics.decoration(room.decoration.as_deref()),
                        tag_badge(cosmetics, &room.tag),
                    ]
                })
                .flatten()
                .take(LISTED_PICTURES),
        )
        .chain(state.selected_room().into_iter().flat_map(|room| {
            room.avatar.as_deref().into_iter().chain(
                room.group_avatars
                    .iter()
                    .flatten()
                    .map(|member| member.avatar.as_str()),
            )
        }))
        // A DM's row shows its nameplate only selected or under the pointer.
        .chain(
            state
                .selected_room()
                .filter(|_| !state.hide_nameplates)
                .and_then(|room| room.nameplate.as_ref())
                .map(|plate| &*plate.picture),
        )
        .chain(
            state
                .discord()
                .friend_requests
                .iter()
                .filter(move |_| list_avatars)
                .filter(|_| state.navigation == Navigation::DirectMessages)
                .filter_map(|request| request.avatar.as_deref()),
        )
        .chain(
            state
                .discord()
                .friends
                .iter()
                .filter(move |_| list_avatars)
                .filter(|_| state.dm_screen == Some(DmScreen::Friends) || state.invite.is_some())
                .flat_map(move |friend| {
                    [
                        friend.avatar.as_deref(),
                        cosmetics.decoration(friend.decoration.as_deref()),
                        tag_badge(cosmetics, &friend.tag),
                    ]
                })
                .flatten(),
        )
        .chain(state.server_settings.iter().flat_map(move |settings| {
            let (first, second) = match &settings.page {
                Some(SettingsPage::Profile(page)) => (page.original.icon.as_deref(), None),
                Some(SettingsPage::Engagement(page)) => (page.widget_image.as_deref(), None),
                Some(SettingsPage::BoostPerks(page)) => (
                    page.original.banner.as_deref(),
                    page.original.splash.as_deref(),
                ),
                Some(
                    SettingsPage::Tag(_)
                    | SettingsPage::Emoji(_)
                    | SettingsPage::Stickers(_)
                    | SettingsPage::Soundboard(_)
                    | SettingsPage::Members(_)
                    | SettingsPage::Roles(_)
                    | SettingsPage::Invites(_)
                    | SettingsPage::Safety(_)
                    | SettingsPage::AuditLog(_)
                    | SettingsPage::Bans(_)
                    | SettingsPage::Integrations(_)
                    | SettingsPage::Template(_)
                    | SettingsPage::Access(_)
                    | SettingsPage::AutoMod(_)
                    | SettingsPage::Community(_),
                )
                | None => (None, None),
            };
            // The tag's badge and the packs it can come from.
            let badges = match &settings.page {
                Some(SettingsPage::Tag(page)) => Some(&page.original),
                _ => None,
            }
            .into_iter()
            .flat_map(|tag| tag.packs.iter().chain(&tag.picture))
            .map(String::as_str);
            // The games Server Profile offers.
            let covers = match &settings.page {
                Some(SettingsPage::Profile(page)) => Some(&page.games),
                _ => None,
            }
            .into_iter()
            .flat_map(|games| games.covers());
            // The bans on the screen.
            let banned = match &settings.page {
                Some(SettingsPage::Bans(page)) if list_avatars => Some(page),
                _ => None,
            }
            .into_iter()
            .flat_map(|page| page.on_screen())
            .map(|ban| ban.user.avatar.as_str());
            // The members in view, and Invites' inviters.
            let listed = match &settings.page {
                Some(SettingsPage::Members(page)) => page.around(),
                _ => &[],
            }
            .iter()
            .map(|member| member.person.avatar.as_str());
            let inviters = match &settings.page {
                Some(SettingsPage::Invites(page)) => page.invites.as_slice(),
                _ => &[],
            }
            .iter()
            .filter_map(|invite| invite.inviter.as_ref())
            .map(|inviter| inviter.avatar.as_str());
            // Integrations' webhooks and apps.
            let connected = match &settings.page {
                Some(SettingsPage::Integrations(page)) => Some(page),
                _ => None,
            };
            let hooks = connected
                .into_iter()
                .flat_map(|page| page.webhooks.iter().flatten())
                .map(|hook| hook.avatar.as_str());
            let apps = connected
                .into_iter()
                .flat_map(|page| page.integrations.iter().flatten())
                .filter_map(|app| app.icon.as_deref());
            // Audit Log's moderators, beside its rows and in its user
            // filter.
            let logged = match &settings.page {
                Some(SettingsPage::AuditLog(page)) => Some(page),
                _ => None,
            };
            let moderators = logged
                .into_iter()
                .flat_map(|page| page.actors.iter().map(|(_, user)| user.avatar.as_str()))
                .filter(|avatar| !avatar.is_empty());
            // Emoji and their uploaders; stickers and theirs.
            let emojis = match &settings.page {
                Some(SettingsPage::Emoji(page)) => page.emojis.as_slice(),
                _ => &[],
            }
            .iter()
            .flat_map(|emoji| {
                let uploader = emoji.user.as_ref().map(|user| user.avatar.as_str());
                [Some(emoji.picture.as_str()), uploader]
            })
            .flatten()
            .filter(|url| !url.is_empty());
            let stickers = match &settings.page {
                Some(SettingsPage::Stickers(page)) => page.stickers.as_slice(),
                _ => &[],
            }
            .iter()
            .flat_map(|sticker| {
                let uploader = sticker.user.as_ref().map(|user| user.avatar.as_str());
                [sticker.picture.as_deref(), uploader]
            })
            .flatten()
            .filter(|url| !url.is_empty());
            // Roles' icons, the open role's members and Add Members' finds.
            let roles = match &settings.page {
                Some(SettingsPage::Roles(page)) => Some(page),
                _ => None,
            };
            let icons = roles
                .into_iter()
                .flat_map(|page| page.original.roles.iter())
                .filter_map(|role| role.icon.as_deref());
            let members = roles
                .into_iter()
                .flat_map(|page| page.shown_members())
                .map(|member| member.avatar.as_str());
            let found = roles
                .into_iter()
                .flat_map(|page| page.adding.iter())
                .flat_map(|adding| adding.found.iter().chain(&adding.chosen))
                .map(|member| member.avatar.as_str());
            first
                .into_iter()
                .chain(second)
                .chain(covers)
                .chain(badges)
                .chain(icons)
                .chain(emojis)
                .chain(stickers)
                .chain(members)
                .chain(found)
                .chain(banned)
                .chain(listed)
                .chain(hooks)
                .chain(apps)
                .chain(inviters)
                .chain(moderators)
        }))
        .chain(state.profile_editor.iter().flat_map(move |editor| {
            // The profile's pictures and its fallback's, which show where
            // the profile's are reset.
            editor.profile.iter().flat_map(move |profile| {
                [&profile.avatar, &profile.fallback.avatar]
                    .into_iter()
                    .chain(cosmetics.background(Some(&profile.banner)))
                    .chain(cosmetics.background(Some(&profile.fallback.banner)))
                    .filter_map(Option::as_deref)
            })
        }))
        .chain(
            state
                .profile
                .iter()
                .chain(&state.panel_profile)
                .flat_map(move |view| {
                    let profile = &view.profile;
                    let effect = cosmetics.effect(profile.effect.as_deref()).and_then(|sku| {
                        state
                            .profile_effects
                            .iter()
                            .find(|effect| effect.sku == sku)
                    });
                    [&profile.avatar]
                        .into_iter()
                        .chain(cosmetics.background(Some(&profile.banner)))
                        .chain(
                            profile
                                .servers
                                .iter()
                                .flat_map(|server| [&server.icon, &server.banner]),
                        )
                        .chain(profile.friends.iter().map(|friend| &friend.avatar))
                        .filter_map(Option::as_deref)
                        .chain(cosmetics.decoration(profile.decoration.as_deref()))
                        .chain(tag_badge(cosmetics, &profile.tag))
                        .chain(
                            cosmetics
                                .frame(Some(&profile.frame))
                                .into_iter()
                                .flat_map(|frame| frame.iter().map(|layer| layer.src.as_str())),
                        )
                        .chain(profile.bio_emoji.iter().map(|emoji| emoji.picture.as_str()))
                        // Its layers are asked for when it first plays.
                        .chain(effect.into_iter().flat_map(move |effect| {
                            effect.still.as_deref().into_iter().chain(
                                effect
                                    .layers
                                    .iter()
                                    .filter(move |_| list_avatars)
                                    .map(|layer| layer.src.as_str()),
                            )
                        }))
                        .chain(
                            cosmetics
                                .badges(&profile.badges)
                                .into_iter()
                                .flatten()
                                .flat_map(|badge| {
                                    std::iter::once(badge.icon.as_str()).chain(
                                        badge.level.iter().map(|level| level.picture.as_str()),
                                    )
                                }),
                        )
                }),
        )
        .chain(
            rooms
                .then(|| state.scoped_rooms())
                .into_iter()
                .flatten()
                .flat_map(|room| &room.people)
                .filter_map(|person| person.avatar.as_deref()),
        )
        .chain(
            state
                .voice
                .participants
                .iter()
                .filter_map(|person| person.avatar.as_deref()),
        )
        .chain(
            timeline
                .iter()
                .filter(move |_| list_avatars)
                .flat_map(move |message| {
                    let reply = message
                        .reply
                        .as_ref()
                        .and_then(|reply| reply.avatar.as_deref());
                    let used = message
                        .used
                        .as_ref()
                        .and_then(|used| used.avatar.as_deref());
                    message
                        .avatar
                        .as_deref()
                        .into_iter()
                        .chain(cosmetics.decoration(message.decoration.as_deref()))
                        .chain(reply)
                        .chain(used)
                        .chain(tag_badge(cosmetics, &message.tag))
                })
                .chain(
                    timeline.iter().flat_map(|message| {
                        message.all_emoji().map(|emoji| emoji.picture.as_str())
                    }),
                ),
        )
        .chain(
            state
                .members
                .iter()
                .filter(move |_| list_avatars)
                .flatten()
                .flat_map(|members| members.iter())
                .chain(state.found_members.iter().filter(move |_| list_avatars))
                .chain(
                    state
                        .role
                        .iter()
                        .filter(move |_| list_avatars)
                        .flat_map(|role| role.members.iter().flatten()),
                )
                .flat_map(move |member| {
                    [
                        member.avatar.as_deref(),
                        cosmetics.decoration(member.decoration.as_deref()),
                        member
                            .nameplate
                            .as_ref()
                            .filter(|_| !state.hide_nameplates)
                            .map(|plate| &*plate.picture),
                        member.group_icon.as_deref(),
                        member.role_icon.as_deref(),
                        tag_badge(cosmetics, &member.tag),
                    ]
                    .into_iter()
                    .flatten()
                }),
        )
        .chain(faces_in_lists(state))
        .chain(
            state
                .discover
                .iter()
                .flat_map(|discover| &discover.guilds)
                .filter_map(|guild| guild.icon.as_deref()),
        )
        .chain(
            state
                .new_dm
                .iter()
                .flat_map(NewDm::people)
                .filter_map(|person| person.avatar.as_deref()),
        )
}

/// The faces and custom emoji of the messages listed outside a conversation:
/// the inbox's mentions, unreads and saved ones, search results and pins.
fn faces_in_lists(state: &AppState) -> impl Iterator<Item = &str> {
    let pins = state.pins.iter().filter_map(|pins| pins.messages.as_ref());
    state
        .recent_mentions
        .iter()
        .map(|(_, message)| &**message)
        .chain(
            state
                .unreads
                .values()
                .flatten()
                .flatten()
                .flat_map(|page| &page.messages),
        )
        .chain(
            state
                .saved
                .list
                .iter()
                .filter_map(|saved| saved.message.as_deref()),
        )
        .chain(
            state
                .search
                .iter()
                .flat_map(|search| &search.results)
                .map(|hit| &hit.message),
        )
        .chain(pins.flatten().flatten())
        .flat_map(|message| {
            message
                .avatar
                .as_deref()
                .into_iter()
                .chain(message.emoji.iter().map(|emoji| emoji.picture.as_str()))
        })
}

/// Whether `url` is a custom emoji's or a sticker's, which the pickers load:
/// Discord's CDN keeps them under /emojis/ and /stickers/.
pub(super) fn is_expression(url: &str) -> bool {
    url.contains("/emojis/") || is_sticker(url)
}

pub(super) fn is_sticker(url: &str) -> bool {
    url.contains("/stickers/")
}

/// The address of the picture of a server tag's badge.
pub(crate) fn tag_badge(cosmetics: Cosmetics, tag: &Option<ServerTag>) -> Option<&str> {
    cosmetics.tag(tag.as_ref())?.badge.as_deref()
}
