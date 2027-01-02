//! This account's own profile, in a Discord server or its main one:
//! fetching it for its editor, reading a picture chosen for it as Discord's
//! client sends one, and saving it. See "Editing one's profile" in
//! docs/discord/people.md.

use std::path::Path;

use base64::Engine;
use icebreak_discord_proto::profile::PICTURE_LIMIT;
use image::{DynamicImage, GenericImageView, ImageFormat, imageops::FilterType};
use serde_json::{Map, Value};

use super::{commands::NOT_DISCORD, *};
use icebreak_model::chat::{Pixels, Wishlist, WishlistItem, file_size};
use icebreak_protocol::chat::{OwnProfile, PickedPicture, ProfileChange, ProfilePicture};

/// The size Discord's client crops a picture to before it sends it: a
/// square avatar, and a banner 17 by 6. One smaller goes at its own size.
const AVATAR: (u32, u32) = (1024, 1024);
const BANNER: (u32, u32) = (2400, 848);
/// The preview's size: as the editor's card gets everyone's pictures, a
/// 128px avatar for its 120px one, and a banner 600 wide.
const AVATAR_PREVIEW: (u32, u32) = (128, 128);
const BANNER_PREVIEW: (u32, u32) = (600, 212);

/// Carries out a command about this account's own profile, or gives back
/// any other.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let events = events.clone();
    match command {
        Command::Account(AccountCommand::OwnProfile { server }) => {
            let guild = guild(server.as_deref());
            let (Ok(discord), Some(guild)) = (discord, guild) else {
                let why = discord.err().unwrap_or(NOT_DISCORD);
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::OwnProfile {
                        server,
                        result: Err(why.into()),
                    },
                ));
                return None;
            };
            let discord = discord.clone();
            tokio::spawn(async move {
                let result = match discord.own_profile_and_card(guild.as_deref()).await {
                    Ok((profile, card)) => {
                        // The main profile's answer is the account card's
                        // too, so it needn't be asked for again.
                        let me = discord.snapshots().borrow().user_id.clone();
                        if let (Some(card), Some(user)) = (card, me) {
                            let card = super::render::chat_profile(
                                &discord,
                                icebreak_discord_proto::ready::PRIVATE,
                                card,
                            );
                            let _ = events.send(Event::People(PeopleEvent::Profile {
                                user,
                                result: Ok(Box::new(card)),
                            }));
                        }
                        Ok(own_profile(&discord, guild.as_deref(), profile))
                    }
                    Err(error) => {
                        tracing::warn!(
                            error = format!("{error:#}"),
                            "could not fetch this account's profile"
                        );
                        Err(format!("Discord didn't send your profile: {error}"))
                    }
                };
                let result = result.map(Box::new);
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::OwnProfile { server, result },
                ));
            });
        }
        Command::People(PeopleCommand::Wishlist { id }) => {
            let Ok(discord) = discord else {
                let _ = events.send(Event::People(PeopleEvent::Wishlist {
                    id,
                    wishlist: Wishlist::Failed,
                }));
                return None;
            };
            let discord = discord.clone();
            tokio::spawn(async move {
                let wishlist = match discord.wishlist(&id).await {
                    Ok(items) => Wishlist::Loaded(
                        items
                            .into_iter()
                            .map(|item| WishlistItem {
                                name: item.name,
                                picture: item.picture,
                            })
                            .collect(),
                    ),
                    Err(error) => wishlist_refusal(&error),
                };
                let _ = events.send(Event::People(PeopleEvent::Wishlist { id, wishlist }));
            });
        }
        // Read-only: what the board names comes from `GET /games` and the
        // applications' public objects.
        Command::People(PeopleCommand::ProfileBoard { user, widgets }) => {
            let Ok(discord) = discord else {
                let _ = events.send(Event::People(PeopleEvent::ProfileBoard { user, widgets }));
                return None;
            };
            let discord = discord.clone();
            tokio::spawn(async move {
                let mut asked: Vec<icebreak_discord_proto::widgets::Widget> =
                    widgets.iter().map(asked_widget).collect();
                discord.name_widgets(&user, &mut asked).await;
                let widgets = widgets
                    .into_iter()
                    .zip(asked)
                    .map(|(widget, named)| named_widget(widget, named))
                    .collect();
                let _ = events.send(Event::People(PeopleEvent::ProfileBoard { user, widgets }));
            });
        }
        Command::People(PeopleCommand::ProfileRecent { user }) => {
            let Ok(discord) = discord else {
                let recent = Vec::new();
                let _ = events.send(Event::People(PeopleEvent::ProfileRecent { user, recent }));
                return None;
            };
            let discord = discord.clone();
            tokio::spawn(async move {
                let recent = match discord.recent_activity(&user).await {
                    Ok(entries) => entries
                        .into_iter()
                        .map(|entry| icebreak_model::chat::RecentActivity {
                            title: entry.title,
                            subtitle: entry.subtitle,
                            picture: entry.picture,
                            music: entry.music,
                            at: entry.at,
                            game: entry.game,
                            streak: entry.streak,
                        })
                        .collect(),
                    Err(error) => {
                        tracing::debug!(%error, "could not get someone's recent activity");
                        Vec::new()
                    }
                };
                let _ = events.send(Event::People(PeopleEvent::ProfileRecent { user, recent }));
            });
        }
        // Read-only, and only on a click, as Discord's client asks.
        Command::People(PeopleCommand::ActivityLinks {
            user,
            session,
            application,
        }) => {
            let Ok(discord) = discord else {
                let why = discord.err().unwrap_or(NOT_DISCORD);
                let _ = events.send(Event::People(PeopleEvent::ActivityLinks {
                    user,
                    session,
                    application,
                    result: Err(why.into()),
                }));
                return None;
            };
            let discord = discord.clone();
            tokio::spawn(async move {
                let result = discord
                    .activity_button_urls(&user, &session, &application)
                    .await
                    .map(|urls| {
                        urls.into_vec()
                            .into_iter()
                            .map(|url| url.map(String::from))
                            .collect()
                    })
                    .map_err(|error| error.to_string());
                let _ = events.send(Event::People(PeopleEvent::ActivityLinks {
                    user,
                    session,
                    application,
                    result,
                }));
            });
        }
        Command::Account(AccountCommand::ProfilePicture { kind, path }) => {
            tokio::task::spawn_blocking(move || {
                let result = read_picture(&path, kind);
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::ProfilePicture { kind, path, result },
                ));
            });
        }
        Command::Account(AccountCommand::SaveProfile { server, change }) => {
            let guild = guild(server.as_deref());
            let (Ok(discord), Some(guild)) = (discord, guild) else {
                let why = discord.err().unwrap_or(NOT_DISCORD);
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::ProfileSaved {
                        server,
                        result: Err(why.into()),
                    },
                ));
                return None;
            };
            let discord = discord.clone();
            tokio::spawn(async move {
                let result = match &guild {
                    Some(guild) => {
                        let (member, profile) = server_bodies(&change);
                        drop(change);
                        discord.save_server_profile(guild, &member, &profile).await
                    }
                    None => {
                        let (user, profile) = main_bodies(&change);
                        let tag = change.primary_server.clone();
                        drop(change);
                        discord
                            .save_main_profile(
                                &user,
                                &profile,
                                tag.as_ref().map(|tag| tag.as_deref()),
                            )
                            .await
                    }
                };
                let result = result.map_err(|error| {
                    tracing::warn!(
                        error = format!("{error:#}"),
                        "could not save this account's profile"
                    );
                    match guild {
                        Some(_) => {
                            format!("There was a problem updating your server profile: {error}")
                        }
                        None => format!("There was a problem updating your profile: {error}"),
                    }
                });
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::ProfileSaved { server, result },
                ));
            });
        }
        Command::Account(AccountCommand::ChangeUsername { username, password }) => {
            let Ok(discord) = discord else {
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::UsernameChanged(Err(NOT_DISCORD.into())),
                ));
                return None;
            };
            let discord = discord.clone();
            tokio::spawn(async move {
                // Discord's client asks for two-factor authentication on
                // any request Discord holds back for it, this one too.
                let result = discord
                    .stepping_up(|| discord.change_username(&username, &password))
                    .await
                    .map_err(|error| {
                        tracing::warn!(
                            error = format!("{error:#}"),
                            "could not change Discord username"
                        );
                        error.to_string()
                    });
                let _ = events.send(Event::Account(
                    Network::Discord,
                    AccountEvent::UsernameChanged(result),
                ));
            });
        }
        other => return Some(other),
    }
    None
}

/// A widget as the service names it.
fn asked_widget(
    widget: &icebreak_model::chat::ProfileWidget,
) -> icebreak_discord_proto::widgets::Widget {
    icebreak_discord_proto::widgets::Widget {
        title: widget.title.clone(),
        application: widget.application.clone(),
        lists_games: widget.lists_games,
        card: None,
        games: widget
            .games
            .iter()
            .map(|game| icebreak_discord_proto::widgets::WidgetGame {
                id: game.id.clone(),
                comment: None,
                name: game.name.clone(),
                icon: game.icon.clone(),
                tags: game.tags.clone(),
            })
            .collect(),
    }
}

/// A widget with the names the service found, and the comments it was asked with.
fn named_widget(
    widget: icebreak_model::chat::ProfileWidget,
    named: icebreak_discord_proto::widgets::Widget,
) -> icebreak_model::chat::ProfileWidget {
    icebreak_model::chat::ProfileWidget {
        title: named.title,
        card: named.card,
        application: widget.application,
        lists_games: widget.lists_games,
        games: widget
            .games
            .into_iter()
            .zip(named.games)
            .map(|(game, named)| icebreak_model::chat::ProfileGame {
                id: game.id,
                name: named.name,
                icon: named.icon,
                comment: game.comment,
                tags: game.tags,
            })
            .collect(),
    }
}

/// What Discord refusing a wishlist means: it's hidden from this account when
/// it's forbidden or said not to exist, as a private one is to anyone else.
fn wishlist_refusal(error: &anyhow::Error) -> Wishlist {
    use icebreak_discord_api::api::Refused;
    match error.downcast_ref::<Refused>() {
        Some(Refused(status)) if matches!(status.as_u16(), 403 | 404) => Wishlist::Hidden,
        _ => {
            tracing::warn!(error = format!("{error:#}"), "could not fetch a wishlist");
            Wishlist::Failed
        }
    }
}

/// The Discord server a profile is in, by its server id: `Some(None)` for
/// the main profile, and none for an id that isn't a server's.
fn guild(server: Option<&str>) -> Option<Option<String>> {
    match server {
        Some(server) => discord::parse_server(server).map(|guild| Some(guild.to_owned())),
        None => Some(None),
    }
}

/// The profile as Icebreak shows it, its fallback's bio's mentions written
/// as names.
fn own_profile(
    discord: &Discord,
    guild: Option<&str>,
    profile: icebreak_discord_proto::profile::OwnProfile,
) -> OwnProfile {
    OwnProfile {
        name: profile.name,
        pronouns: profile.pronouns,
        bio: profile.bio,
        avatar: profile.avatar,
        banner: profile.banner,
        accent: profile.accent,
        fallback: render::chat_profile(discord, guild.unwrap_or_default(), profile.fallback),
    }
}

/// A picture as Discord's client sends it: a data URI, or null to go by
/// the fallback's.
pub(super) fn picture(picture: &Option<PickedPicture>) -> Value {
    match picture {
        Some(picture) => Value::String(format!(
            "data:{};base64,{}",
            picture.mime,
            base64::engine::general_purpose::STANDARD.encode(&picture.data)
        )),
        None => Value::Null,
    }
}

/// What Discord's client sends for a change in a server: the member's
/// fields, its nickname and avatar, for `PATCH /guilds/{id}/members/@me`,
/// and the profile's, its banner, bio and pronouns, for `PATCH
/// /guilds/{id}/profile/@me`. An empty text goes by the main profile's.
fn server_bodies(change: &ProfileChange) -> (Value, Value) {
    let (mut member, mut profile) = (Map::new(), Map::new());
    if let Some(nick) = &change.name {
        member.insert("nick".into(), nick.as_str().into());
    }
    if let Some(avatar) = &change.avatar {
        member.insert("avatar".into(), picture(avatar));
    }
    if let Some(banner) = &change.banner {
        profile.insert("banner".into(), picture(banner));
    }
    if let Some(bio) = &change.bio {
        profile.insert("bio".into(), bio.as_str().into());
    }
    if let Some(pronouns) = &change.pronouns {
        profile.insert("pronouns".into(), pronouns.as_str().into());
    }
    (Value::Object(member), Value::Object(profile))
}

/// What Discord's client sends for a change to the main profile: the
/// user's fields, its display name and avatar, for `PATCH /users/@me`, and
/// the profile's, its bio, pronouns, banner and banner colour, for `PATCH
/// /users/@me/profile`. An empty display name goes by the username. The
/// server tag is neither's: Discord's editor sends it to `PUT
/// /users/@me/clan`; see `Discord::save_main_profile`.
fn main_bodies(change: &ProfileChange) -> (Value, Value) {
    let (mut user, mut profile) = (Map::new(), Map::new());
    if let Some(name) = &change.name {
        user.insert("global_name".into(), name.as_str().into());
    }
    if let Some(avatar) = &change.avatar {
        user.insert("avatar".into(), picture(avatar));
    }
    if let Some(bio) = &change.bio {
        profile.insert("bio".into(), bio.as_str().into());
    }
    if let Some(pronouns) = &change.pronouns {
        profile.insert("pronouns".into(), pronouns.as_str().into());
    }
    if let Some(banner) = &change.banner {
        profile.insert("banner".into(), picture(banner));
    }
    if let Some(accent) = change.accent {
        profile.insert("accent_color".into(), accent.into());
    }
    if let Some(theme) = change.theme {
        profile.insert("theme_colors".into(), serde_json::json!(theme));
    }
    if let Some(style) = &change.name_style {
        user.insert(
            "display_name_font_id".into(),
            serde_json::json!(style.map(|style| style.font)),
        );
        user.insert(
            "display_name_effect_id".into(),
            serde_json::json!(style.map(|style| style.effect)),
        );
        user.insert(
            "display_name_colors".into(),
            serde_json::json!(style.as_ref().map(|style| style.colors())),
        );
    }
    (Value::Object(user), Value::Object(profile))
}

/// The picture at `path` as Discord's client sends it for a profile: cropped
/// from its middle to a square avatar or a 17 by 6 banner, at most
/// [`AVATAR`] or [`BANNER`], with a preview at the editor's size. Only the
/// file to send and the preview stay; the decoded picture goes. An animated
/// GIF goes as it is, so it stays animated.
pub(super) fn read_picture(path: &Path, kind: ProfilePicture) -> Result<PickedPicture, String> {
    let (largest, preview) = match kind {
        ProfilePicture::Avatar => (AVATAR, AVATAR_PREVIEW),
        ProfilePicture::Banner => (BANNER, BANNER_PREVIEW),
    };
    read_shaped(path, largest, preview, "a profile picture")
}

/// The picture at `path` as Discord's client sends it: cropped from its
/// middle to the shape of `largest`, and at most that, with a preview of
/// `preview`'s size. `what` names it in an error, such as "a profile
/// picture".
pub(super) fn read_shaped(
    path: &Path,
    largest: (u32, u32),
    preview: (u32, u32),
    what: &str,
) -> Result<PickedPicture, String> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let size = std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .ok_or_else(|| format!("Icebreak could not read {name}."))?
        .len();
    if size > PICTURE_LIMIT {
        return Err(format!(
            "{name} is {}; {what} can be up to {}.",
            file_size(size),
            file_size(PICTURE_LIMIT)
        ));
    }
    let data = std::fs::read(path).map_err(|_| format!("Icebreak could not read {name}."))?;
    let not_a_picture = || format!("{name} isn't a PNG, JPG, GIF or WebP picture.");
    let format = image::guess_format(&data)
        .ok()
        .filter(|format| {
            matches!(
                format,
                ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP
            )
        })
        .ok_or_else(not_a_picture)?;
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(&data), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|error| {
        tracing::info!(%error, "could not decode {what}");
        not_a_picture()
    })?;
    let cropped = crop(&decoded, largest);
    drop(decoded);
    let small = cropped.thumbnail_exact(preview.0, preview.1).into_rgba8();
    let preview = Arc::new(Picture {
        width: small.width(),
        height: small.height(),
        rgba: Pixels::new(small.width(), small.height(), small.into_raw()),
        animation: None,
    });
    if format == ImageFormat::Gif {
        return Ok(PickedPicture {
            mime: "image/gif",
            data: data.into(),
            preview,
        });
    }
    drop(data);
    // A picture with transparency stays a PNG; a photo goes as a JPEG,
    // a fraction of the size.
    let mut file = std::io::Cursor::new(Vec::new());
    let mime = if cropped.color().has_alpha() {
        cropped
            .write_to(&mut file, ImageFormat::Png)
            .map_err(|_| not_a_picture())?;
        "image/png"
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 90)
            .encode_image(&cropped.into_rgb8())
            .map_err(|_| not_a_picture())?;
        "image/jpeg"
    };
    Ok(PickedPicture {
        mime,
        data: file.into_inner().into(),
        preview,
    })
}

/// The middle of `picture` in the shape of `largest`, shrunk to it if it's
/// larger.
fn crop(picture: &DynamicImage, largest: (u32, u32)) -> DynamicImage {
    let (width, height) = picture.dimensions();
    // The widest part of the shape that fits, as whole pixels.
    let (shape_width, shape_height) = largest;
    let (crop_width, crop_height) = if u64::from(width) * u64::from(shape_height)
        > u64::from(height) * u64::from(shape_width)
    {
        let crop_width =
            (u64::from(height) * u64::from(shape_width) / u64::from(shape_height)) as u32;
        (crop_width.max(1), height)
    } else {
        let crop_height =
            (u64::from(width) * u64::from(shape_height) / u64::from(shape_width)) as u32;
        (width, crop_height.max(1))
    };
    let cropped = picture.crop_imm(
        (width - crop_width) / 2,
        (height - crop_height) / 2,
        crop_width,
        crop_height,
    );
    if crop_width > shape_width {
        cropped.resize_exact(shape_width, shape_height, FilterType::Lanczos3)
    } else {
        cropped
    }
}

#[cfg(test)]
mod tests;
