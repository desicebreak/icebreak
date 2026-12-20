//! Emoji and Stickers, as Discord's server settings have them: the
//! server's emoji, static and animated, each renamed or deleted at once,
//! and its stickers in boost levels' slots; a new one comes from a file
//! chosen, with no editor. Members with Manage Expressions may change
//! every one, those with Create Expressions only their own.

use super::*;
use crate::application::state::server_settings::expressions::{
    EMOJI_NAME_LIMIT, EmojiInput, EmojiPage, ExpressionRules, NO_SLOTS, STICKER_DESCRIPTION_LIMIT,
    STICKER_NAME_LIMIT, STICKER_TAGS_LIMIT, StickerDraft, StickerInput, StickersPage,
};
use crate::chat::{
    EmojiAction, GuildSettings, PickedPicture, ServerEmoji, ServerSticker, StickerAction,
    StickerForm,
};

/// What the window asks of this area.
pub trait ServerSettingsExpressionsQueries {
    /// What this account may do on a server's Emoji and Stickers.
    fn expression_rules(&self, server: &str) -> ExpressionRules<'_>;
}

#[doc(hidden)]
pub trait ServerSettingsExpressionsActions {
    /// Something done on Emoji.
    fn emoji_input(&mut self, input: EmojiInput) -> Vec<Effect>;
    fn emojis_changed(
        &mut self,
        server: String,
        upload: bool,
        result: Result<(), String>,
        emojis: Option<Vec<ServerEmoji>>,
    );
    /// Something done on Stickers.
    fn sticker_input(&mut self, input: StickerInput) -> Vec<Effect>;
    fn stickers_changed(
        &mut self,
        server: String,
        form: bool,
        result: Result<(), String>,
        stickers: Option<Vec<ServerSticker>>,
    );
    /// A server's stickers changed elsewhere, or by this account.
    fn server_stickers(&mut self, server: String, stickers: Vec<ServerSticker>);
    /// Emoji asks Discord again once the snapshot's emoji changed, as
    /// GUILD_EMOJIS_UPDATE changes them, unless its own requests will
    /// bring the list anyway. A page just loaded only notes them.
    #[cfg(feature = "discord")]
    fn follow_emojis(&mut self) -> Vec<Effect>;
    fn settings_server(&self) -> Option<String>;
}

trait ServerSettingsExpressionsHelpers {
    fn emoji_page(&mut self) -> Option<&mut EmojiPage>;
    fn stickers_page(&mut self) -> Option<&mut StickersPage>;
}

/// An emoji's name as Discord's client makes it: only letters, digits and
/// `_`, at most 32, and at least 2, padded with `_`.
pub fn emoji_name(name: &str) -> String {
    let mut name: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(EMOJI_NAME_LIMIT)
        .collect();
    while name.len() < 2 {
        name.push('_');
    }
    name
}
impl ServerSettingsExpressionsQueries for Application {
    fn expression_rules(&self, server: &str) -> ExpressionRules<'_> {
        ExpressionRules {
            manage: self.may(server, Permission::ManageExpressions),
            create: self.may(server, Permission::CreateExpressions),
            me: self.state.discord_user.as_deref(),
        }
    }
}

impl ServerSettingsExpressionsActions for Application {
    fn emoji_input(&mut self, input: EmojiInput) -> Vec<Effect> {
        let Some(server) = self.settings_server() else {
            return vec![];
        };
        let owners = |page: &EmojiPage, id: &str| {
            page.emojis
                .iter()
                .find(|emoji| emoji.id == id)
                .map(|emoji| emoji.user.as_ref().map(|user| user.id.clone()))
        };
        let rules = self.expression_rules(&server);
        let (manage, create, me) = (rules.manage, rules.create, rules.me.map(str::to_owned));
        let may = |owner: Option<Option<String>>| {
            let rules = ExpressionRules {
                manage,
                create,
                me: me.as_deref(),
            };
            owner.is_some_and(|owner| rules.may_change(owner.as_deref()))
        };
        let Some(page) = self.emoji_page() else {
            return vec![];
        };
        let action = match input {
            EmojiInput::Rename { id, name } => {
                let name = emoji_name(name.trim());
                let Some(emoji) = page
                    .emojis
                    .iter_mut()
                    .find(|emoji| emoji.id == id && emoji.name != name)
                else {
                    return vec![];
                };
                if !may(Some(emoji.user.as_ref().map(|user| user.id.clone()))) {
                    return vec![];
                }
                emoji.name.clone_from(&name);
                EmojiAction::Rename { id, name }
            }
            EmojiInput::Delete(id) => {
                if !may(owners(page, &id)) {
                    return vec![];
                }
                // Gone at once, as in Discord's client.
                page.emojis.retain(|emoji| emoji.id != id);
                EmojiAction::Delete(id)
            }
            EmojiInput::Name(name) => {
                if let Some(upload) = page.upload.as_mut().filter(|upload| !upload.saving) {
                    // Discord's field makes spaces `_` as they're typed.
                    upload.name = name.replace(char::is_whitespace, "_");
                }
                return vec![];
            }
            EmojiInput::Cancel => {
                if page.upload.as_ref().is_some_and(|upload| !upload.saving) {
                    page.upload = None;
                }
                return vec![];
            }
            EmojiInput::Finish => {
                let free = page
                    .upload
                    .as_ref()
                    .map(|upload| page.free(upload.animated()));
                let Some(upload) = page
                    .upload
                    .as_mut()
                    .filter(|upload| !upload.saving && upload.name.chars().count() >= 2)
                else {
                    return vec![];
                };
                let Some(picture) = upload.picture.clone() else {
                    return vec![];
                };
                if free == Some(0) {
                    upload.error = Some(crate::i18n::tr(NO_SLOTS).to_owned());
                    return vec![];
                }
                upload.name = emoji_name(&upload.name);
                upload.saving = true;
                upload.error = None;
                EmojiAction::Upload {
                    name: upload.name.clone(),
                    picture,
                }
            }
        };
        page.pending += 1;
        vec![Effect::Backend(Command::Discord(DiscordCommand::Emoji {
            server,
            action,
        }))]
    }

    fn emojis_changed(
        &mut self,
        server: String,
        upload: bool,
        result: Result<(), String>,
        emojis: Option<Vec<ServerEmoji>>,
    ) {
        if self.settings_server().as_deref() != Some(&server) {
            return;
        }
        #[cfg(feature = "discord")]
        let seen = self
            .discord_place(&server)
            .map(|(known, _, _)| known.emojis.clone());
        let mut error = None;
        let Some(page) = self.emoji_page() else {
            return;
        };
        #[cfg(feature = "discord")]
        if emojis.is_some() {
            page.seen = seen;
        }
        page.answered(emojis);
        match (upload, result) {
            (true, Ok(())) => page.upload = None,
            (true, Err(why)) => {
                if let Some(upload) = &mut page.upload {
                    upload.saving = false;
                    upload.error = Some(why);
                }
            }
            (false, result) => error = result.err(),
        }
        if let Some(settings) = &mut self.state.server_settings {
            settings.error = error;
        }
    }

    fn sticker_input(&mut self, input: StickerInput) -> Vec<Effect> {
        let Some(server) = self.settings_server() else {
            return vec![];
        };
        let rules = self.expression_rules(&server);
        let (manage, create, me) = (rules.manage, rules.create, rules.me.map(str::to_owned));
        let rules = ExpressionRules {
            manage,
            create,
            me: me.as_deref(),
        };
        let Some(page) = self.stickers_page() else {
            return vec![];
        };
        let owner = |page: &StickersPage, id: &str| {
            page.stickers
                .iter()
                .find(|sticker| sticker.id == id)
                .map(|sticker| sticker.user_id.clone())
        };
        let saving = page.draft.as_ref().is_some_and(|draft| draft.saving);
        let action = match input {
            StickerInput::Upload => {
                if (manage || create) && !page.full() && !saving {
                    page.draft = Some(StickerDraft::default());
                }
                return vec![];
            }
            StickerInput::Edit(id) => {
                let may = owner(page, &id).is_some_and(|owner| rules.may_change(owner.as_deref()));
                let sticker = page.stickers.iter().find(|sticker| sticker.id == id);
                if let Some(sticker) = sticker.filter(|_| may && !saving) {
                    page.draft = Some(StickerDraft {
                        editing: Some(id),
                        form: sticker.form.clone(),
                        ..StickerDraft::default()
                    });
                }
                return vec![];
            }
            StickerInput::Name(text) => {
                page.write(|form| &mut form.name, text, STICKER_NAME_LIMIT);
                return vec![];
            }
            StickerInput::Tags(text) => {
                page.write(|form| &mut form.tags, text, STICKER_TAGS_LIMIT);
                return vec![];
            }
            StickerInput::Description(text) => {
                page.write(
                    |form| &mut form.description,
                    text,
                    STICKER_DESCRIPTION_LIMIT,
                );
                return vec![];
            }
            StickerInput::Cancel => {
                if !saving {
                    page.draft = None;
                }
                return vec![];
            }
            StickerInput::Save => {
                let Some(draft) = page.draft.as_mut().filter(|draft| draft.ready()) else {
                    return vec![];
                };
                draft.saving = true;
                draft.error = None;
                let form = StickerForm {
                    name: draft.form.name.trim().to_owned(),
                    tags: draft.form.tags.trim().to_owned(),
                    description: draft.form.description.trim().to_owned(),
                };
                match (&draft.editing, &draft.file) {
                    (Some(id), _) => StickerAction::Edit {
                        id: id.clone(),
                        form,
                    },
                    (None, Some(file)) => StickerAction::Upload {
                        form,
                        file: file.clone(),
                    },
                    (None, None) => return vec![],
                }
            }
            StickerInput::Delete(id) => {
                if !owner(page, &id).is_some_and(|owner| rules.may_change(owner.as_deref())) {
                    return vec![];
                }
                page.stickers.retain(|sticker| sticker.id != id);
                StickerAction::Delete(id)
            }
        };
        page.pending += 1;
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::Stickers {
                server,
                action: Box::new(action),
            },
        ))]
    }

    fn stickers_changed(
        &mut self,
        server: String,
        form: bool,
        result: Result<(), String>,
        stickers: Option<Vec<ServerSticker>>,
    ) {
        if self.settings_server().as_deref() != Some(&server) {
            return;
        }
        let mut error = None;
        let Some(page) = self.stickers_page() else {
            return;
        };
        page.answered(stickers);
        match (form, result) {
            (true, Ok(())) => page.draft = None,
            (true, Err(why)) => {
                if let Some(draft) = &mut page.draft {
                    draft.saving = false;
                    draft.error = Some(why);
                }
            }
            (false, result) => error = result.err(),
        }
        if let Some(settings) = &mut self.state.server_settings {
            settings.error = error;
        }
    }

    fn server_stickers(&mut self, server: String, stickers: Vec<ServerSticker>) {
        self.follow_picker_stickers(&server, &stickers);
        if self.settings_server().as_deref() != Some(&server) {
            return;
        }
        if let Some(page) = self.stickers_page().filter(|page| page.pending == 0) {
            page.follow(stickers);
        }
    }

    #[cfg(feature = "discord")]
    fn follow_emojis(&mut self) -> Vec<Effect> {
        let Some(server) = self.settings_server() else {
            return vec![];
        };
        let Some(now) = self
            .discord_place(&server)
            .map(|(known, _, _)| known.emojis.clone())
        else {
            return vec![];
        };
        let Some(page) = self.emoji_page() else {
            return vec![];
        };
        let changed = page
            .seen
            .as_ref()
            .is_some_and(|seen| !Arc::ptr_eq(seen, &now));
        if page.seen.is_none() || page.pending > 0 {
            page.seen = Some(now);
            return vec![];
        }
        if !changed {
            return vec![];
        }
        page.seen = Some(now);
        page.pending += 1;
        vec![Effect::Backend(Command::Discord(DiscordCommand::Emoji {
            server,
            action: EmojiAction::Reload,
        }))]
    }

    fn settings_server(&self) -> Option<String> {
        self.state
            .server_settings
            .as_ref()
            .map(|settings| settings.server.clone())
    }
}

impl ServerSettingsExpressionsHelpers for Application {
    fn emoji_page(&mut self) -> Option<&mut EmojiPage> {
        match self.state.server_settings.as_mut()?.page.as_mut()? {
            Page::Emoji(page) => Some(page),
            _ => None,
        }
    }

    fn stickers_page(&mut self) -> Option<&mut StickersPage> {
        match self.state.server_settings.as_mut()?.page.as_mut()? {
            Page::Stickers(page) => Some(page),
            _ => None,
        }
    }
}
