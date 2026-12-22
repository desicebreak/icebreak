//! Emoji and Stickers in a Discord server's settings.

use super::*;
use icebreak_discord_proto::ready::permission;
use icebreak_model::chat::Picture;
use icebreak_protocol::chat::{
    EmojiAction, GuildSettings, PickedPicture, RoleMember, ServerEmoji, ServerPicture,
    ServerSettingsPage, ServerSticker, SettingsSection, StickerAction, StickerForm,
};

const SERVER: &str = "discord:10";

fn person(id: &str) -> RoleMember {
    RoleMember {
        id: id.into(),
        name: format!("user{id}"),
        username: None,
        avatar: format!("https://cdn/{id}.png"),
    }
}

/// An emoji uploaded by `by`.
fn emoji(id: &str, animated: bool, by: &str) -> ServerEmoji {
    ServerEmoji {
        id: id.into(),
        name: format!("emoji{id}"),
        animated,
        available: true,
        user: Some(person(by)),
        picture: format!("https://cdn/emojis/{id}.png"),
    }
}

fn sticker(id: &str, by: &str) -> ServerSticker {
    ServerSticker {
        id: id.into(),
        form: StickerForm {
            name: format!("sticker{id}"),
            tags: "smile".into(),
            description: String::new(),
        },
        format: 1,
        available: true,
        user_id: Some(by.into()),
        user: Some(person(by)),
        picture: Some(format!("https://cdn/stickers/{id}.png")),
    }
}

fn picked(mime: &'static str) -> PickedPicture {
    PickedPicture {
        mime,
        data: Arc::from(&b"picture"[..]),
        preview: Arc::new(Picture::default()),
    }
}

fn settings(tier: u8, features: &[&str]) -> GuildSettings {
    GuildSettings {
        premium_tier: tier,
        features: features.iter().map(|&feature| feature.into()).collect(),
        ..GuildSettings::default()
    }
}

fn open(app: &mut Application, section: SettingsSection, page: ServerSettingsPage) {
    app.dispatch(Action::Settings(SettingsAction::OpenServerSettings(
        SERVER.into(),
    )));
    app.dispatch(Action::Settings(SettingsAction::ServerSettingsSection(
        section,
    )));
    app.apply(Event::Server(ServerEvent::ServerSettingsLoaded {
        server: SERVER.into(),
        section,
        result: Ok(page),
    }));
}

fn emojis(app: &Application) -> &EmojiPage {
    match &app.state.server_settings.as_ref().unwrap().page {
        Some(SettingsPage::Emoji(page)) => page,
        _ => panic!("Emoji isn't open"),
    }
}

fn stickers(app: &Application) -> &StickersPage {
    match &app.state.server_settings.as_ref().unwrap().page {
        Some(SettingsPage::Stickers(page)) => page,
        _ => panic!("Stickers isn't open"),
    }
}

fn emoji_asked(effects: Vec<Effect>) -> Option<EmojiAction> {
    match <[_; 1]>::try_from(effects).ok()? {
        [Effect::Backend(Command::Server(ServerCommand::Emoji { server, action }))]
            if server == SERVER =>
        {
            Some(action)
        }
        _ => None,
    }
}

fn sticker_asked(effects: Vec<Effect>) -> Option<StickerAction> {
    match <[_; 1]>::try_from(effects).ok()? {
        [Effect::Backend(Command::Server(ServerCommand::Stickers { server, action }))]
            if server == SERVER =>
        {
            Some(*action)
        }
        _ => None,
    }
}

/// Discord's answer to Emoji, with the list as it now stands.
fn emojis_now(app: &mut Application, upload: bool, list: Vec<ServerEmoji>) {
    app.apply(Event::Server(ServerEvent::EmojisChanged {
        server: SERVER.into(),
        upload,
        result: Ok(()),
        emojis: Some(list),
    }));
}

mod emoji_pages;
mod launcher;
mod sticker_pages;
mod top_emojis;
