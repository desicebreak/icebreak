//! Files dropped on Emoji, Stickers or Soundboard. One is the same as
//! choosing it with Upload; several emoji go up one after another, each
//! named after its file, as in Discord's client.

use super::*;
use icebreak_app_state::state::server_settings::expressions::EmojiPage;
use icebreak_app_state::{SoundInput, StickerInput};
use icebreak_protocol::chat::EmojiAction;
use std::path::Path;

pub(super) trait ServerSettingsDrops {
    fn drop_emojis(&mut self, paths: Vec<PathBuf>) -> Vec<Effect>;
    fn drop_sticker(&mut self, path: PathBuf) -> Vec<Effect>;
    fn drop_sound(&mut self, path: PathBuf) -> Vec<Effect>;
    /// Whether Stickers or Soundboard has its form open.
    fn form_open(&self) -> bool;
    /// The first dropped emoji's file was read: it's sent, or says why not.
    fn dropped_emoji_read(
        &mut self,
        path: &Path,
        result: Result<PickedPicture, String>,
    ) -> Vec<Effect>;
    /// Discord answered for the first dropped emoji: the next is read.
    fn dropped_emoji_done(&mut self, result: Result<(), String>) -> Vec<Effect>;
}

/// The Emoji page, when it's open.
fn emoji_page(app: &mut Application) -> Option<&mut EmojiPage> {
    match app.state.server_settings.as_mut()?.page.as_mut()? {
        Page::Emoji(page) => Some(page),
        _ => None,
    }
}

/// Reads the first of the files still to go.
fn read_next(app: &mut Application) -> Vec<Effect> {
    let Some(path) = emoji_page(app).and_then(|page| page.dropped.front().cloned()) else {
        return vec![];
    };
    if let Some(settings) = &mut app.state.server_settings {
        settings.reading = Some((ServerPicture::Emoji, path.clone()));
    }
    vec![Effect::Backend(Command::Server(
        ServerCommand::ServerPicture {
            kind: ServerPicture::Emoji,
            path,
        },
    ))]
}

impl ServerSettingsDrops for Application {
    fn drop_emojis(&mut self, mut paths: Vec<PathBuf>) -> Vec<Effect> {
        if paths.len() == 1 {
            return self.pick_server_picture(ServerPicture::Emoji, paths.remove(0));
        }
        let reading = self
            .state
            .server_settings
            .as_ref()
            .is_none_or(|settings| settings.reading.is_some());
        let Some(server) = self.settings_server() else {
            return vec![];
        };
        let rules = self.expression_rules(&server);
        let may = rules.manage || rules.create;
        let Some(page) = emoji_page(self) else {
            return vec![];
        };
        if !may || reading || page.upload.is_some() || !page.dropped.is_empty() {
            return vec![];
        }
        page.dropped = paths.into();
        page.refused.clear();
        read_next(self)
    }

    fn drop_sticker(&mut self, path: PathBuf) -> Vec<Effect> {
        // A new sticker's form already open keeps what's written in it.
        if !self.form_open() {
            self.sticker_input(StickerInput::Upload);
        }
        self.pick_server_picture(ServerPicture::Sticker, path)
    }

    fn drop_sound(&mut self, path: PathBuf) -> Vec<Effect> {
        if !self.form_open() {
            self.soundboard_input(SoundInput::Upload);
        }
        self.soundboard_input(SoundInput::PickFile(path))
    }

    fn form_open(&self) -> bool {
        let settings = self.state.server_settings.as_ref();
        match settings.and_then(|settings| settings.page.as_ref()) {
            Some(Page::Stickers(page)) => page.draft.is_some(),
            Some(Page::Soundboard(page)) => page.draft.is_some(),
            _ => false,
        }
    }

    fn dropped_emoji_read(
        &mut self,
        path: &Path,
        result: Result<PickedPicture, String>,
    ) -> Vec<Effect> {
        let Some(server) = self.settings_server() else {
            return vec![];
        };
        let Some(page) = emoji_page(self) else {
            return vec![];
        };
        let picture = result.and_then(|picture| {
            if page.free(picture.mime == "image/gif") == 0 {
                let words = icebreak_app_state::state::server_settings::expressions::NO_SLOTS;
                return Err(icebreak_text::i18n::tr(words).to_owned());
            }
            Ok(picture)
        });
        let picture = match picture {
            Ok(picture) => picture,
            Err(why) => return self.dropped_emoji_done(Err(why)),
        };
        page.pending += 1;
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        vec![Effect::Backend(Command::Server(ServerCommand::Emoji {
            server,
            action: EmojiAction::Upload {
                name: emoji_name(&stem),
                picture,
            },
        }))]
    }

    fn dropped_emoji_done(&mut self, result: Result<(), String>) -> Vec<Effect> {
        let Some(page) = emoji_page(self) else {
            return vec![];
        };
        let path = page.dropped.pop_front().unwrap_or_default();
        if let Err(why) = result {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            page.refused.push(format!("{file}: {why}"));
        }
        read_next(self)
    }
}
