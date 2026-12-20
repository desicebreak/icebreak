//! Window-local state and synchronization for Server Settings: open dropdown,
//! active text fields (`Typed`), Escape dialog closing, picture/sound pickers,
//! and image loading for the open page.

use std::collections::HashMap;

use icebreak_core::{
    application::{
        Action, BanInput, EmojiInput, InviteInput, MemberInput, Ownership, OwnershipInput,
        RoleInput, ServerExtraInput, ServerSettings, SettingsPage, SettingsText, SoundInput,
        StickerInput,
    },
    chat::ServerPicture,
};
use rune::TextEdit;

use crate::window::Window;

/// Which dropdown is open, at most one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    SystemChannel,
    AfkChannel,
    AfkTimeout,
    MembersSort,
    MembersPageSize,
    AuditUser,
    AuditAction,
    PauseHours,
    WebhookChannel,
}

impl Drop {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::SystemChannel => "system-channel",
            Self::AfkChannel => "afk-channel",
            Self::AfkTimeout => "afk-timeout",
            Self::MembersSort => "members-sort",
            Self::MembersPageSize => "members-page-size",
            Self::AuditUser => "audit-user",
            Self::AuditAction => "audit-action",
            Self::PauseHours => "pause-hours",
            Self::WebhookChannel => "webhook-channel",
        }
    }
}

/// A field the window types in, and what it last told the core, so a
/// frame with no typing sends nothing and a change the core made (Reset)
/// shows.
pub struct Typed {
    pub edit: TextEdit,
    told: String,
}

impl Typed {
    pub(super) fn new(text: &str) -> Self {
        Self {
            edit: TextEdit::new(text),
            told: text.to_owned(),
        }
    }

    /// What was typed since the last look, to tell the core; otherwise
    /// the core's text, when it changed it, replaces the field's.
    pub(super) fn follow(&mut self, core: &str) -> Option<String> {
        if self.edit.text != self.told {
            self.told.clone_from(&self.edit.text);
            return Some(self.told.clone());
        }
        if core != self.told {
            self.edit.replace_text(core.to_owned());
            core.clone_into(&mut self.told);
        }
        None
    }
}

impl Default for Typed {
    fn default() -> Self {
        Self::new("")
    }
}

/// The window's own while the settings are open.
#[derive(Default)]
pub struct ServerSettingsUi {
    /// The server whose settings these are, while they're open.
    pub(super) server: Option<String>,
    pub open: Option<Drop>,
    /// The member on Members whose moderation shows, by id.
    pub menu: Option<String>,
    /// The role on Roles whose More menu is open, by id.
    pub role_more: Option<String>,
    pub name: Typed,
    pub description: Typed,
    pub member_search: Typed,
    pub ban_query: Typed,
    /// The server's name to delete it, or the emailed code to give it away.
    pub ownership: Typed,
    /// Integrations webhook creation name.
    pub webhook_name: Typed,
    /// Server Template creation fields.
    pub template_name: Typed,
    pub template_desc: Typed,
    /// Emoji upload name and inline rename drafts by emoji id.
    pub emoji_upload_name: Typed,
    pub emoji_renames: HashMap<String, Typed>,
    /// Sticker upload/edit dialog fields.
    pub sticker_name: Typed,
    pub sticker_tags: Typed,
    pub sticker_desc: Typed,
    /// Soundboard upload/edit dialog fields.
    pub sound_name: Typed,
    pub sound_emoji: Typed,
    /// Roles list, editor, permissions, and member/candidate searches.
    pub role_search: Typed,
    pub role_name: Typed,
    pub role_emoji: Typed,
    pub role_perm_search: Typed,
    pub role_member_search: Typed,
    pub role_add_search: Typed,
}

impl Window {
    /// Follows the core's settings: fresh fields as they open (or open on
    /// another server), typing to the core, the core's texts to the fields.
    pub(crate) fn sync_server_settings(&mut self) {
        let Some(core) = self.client.state().server_settings.as_ref() else {
            if self.server_settings_ui.server.is_some() {
                self.server_settings_ui = ServerSettingsUi::default();
            }
            return;
        };
        if self.server_settings_ui.server.as_deref() != Some(core.server.as_str()) {
            self.server_settings_ui = ServerSettingsUi {
                server: Some(core.server.clone()),
                ..ServerSettingsUi::default()
            };
        }
        let mut actions = Vec::new();
        let ui = &mut self.server_settings_ui;
        match &core.page {
            Some(SettingsPage::Profile(page)) => {
                if let Some(text) = ui.name.follow(&page.name) {
                    actions.push(Action::WriteServerSetting {
                        field: SettingsText::Name,
                        text,
                    });
                }
                if let Some(text) = ui.description.follow(&page.description) {
                    actions.push(Action::WriteServerSetting {
                        field: SettingsText::Description,
                        text,
                    });
                }
            }
            Some(SettingsPage::Bans(page)) => {
                if let Some(text) = ui.ban_query.follow(&page.query) {
                    actions.push(Action::Bans(BanInput::Query(text)));
                }
            }
            Some(SettingsPage::Members(page)) => {
                // Searched on Enter, once the typing settles.
                if ui.member_search.edit.text.is_empty() && !page.text.is_empty() {
                    actions.push(Action::Members(MemberInput::Search(String::new())));
                }
            }
            Some(SettingsPage::Integrations(page)) => {
                if let Some(text) = ui.webhook_name.follow(&page.new_name) {
                    actions.push(Action::ServerExtra(ServerExtraInput::WebhookName(text)));
                }
            }
            Some(SettingsPage::Template(page)) => {
                if let Some(text) = ui.template_name.follow(&page.new_name) {
                    actions.push(Action::ServerExtra(ServerExtraInput::TemplateName(text)));
                }
                if let Some(text) = ui.template_desc.follow(&page.new_description) {
                    actions.push(Action::ServerExtra(ServerExtraInput::TemplateDescription(
                        text,
                    )));
                }
            }
            Some(SettingsPage::Emoji(page)) => {
                ui.emoji_renames
                    .retain(|id, _| page.emojis.iter().any(|e| &e.id == id));
                for emoji in &page.emojis {
                    let entry = ui
                        .emoji_renames
                        .entry(emoji.id.clone())
                        .or_insert_with(|| Typed::new(&emoji.name));
                    if entry.told != emoji.name && entry.edit.text == entry.told {
                        entry.edit.replace_text(emoji.name.clone());
                        entry.told.clone_from(&emoji.name);
                    }
                }
                match &page.upload {
                    Some(upload) => {
                        if let Some(text) = ui.emoji_upload_name.follow(&upload.name) {
                            actions.push(Action::Emoji(EmojiInput::Name(text)));
                        }
                    }
                    None => ui.emoji_upload_name = Typed::default(),
                }
            }
            Some(SettingsPage::Stickers(page)) => match &page.draft {
                Some(draft) => {
                    if let Some(text) = ui.sticker_name.follow(&draft.form.name) {
                        actions.push(Action::Stickers(StickerInput::Name(text)));
                    }
                    if let Some(text) = ui.sticker_tags.follow(&draft.form.tags) {
                        actions.push(Action::Stickers(StickerInput::Tags(text)));
                    }
                    if let Some(text) = ui.sticker_desc.follow(&draft.form.description) {
                        actions.push(Action::Stickers(StickerInput::Description(text)));
                    }
                }
                None => {
                    ui.sticker_name = Typed::default();
                    ui.sticker_tags = Typed::default();
                    ui.sticker_desc = Typed::default();
                }
            },
            Some(SettingsPage::Soundboard(page)) => match &page.draft {
                Some(draft) => {
                    if let Some(text) = ui.sound_name.follow(&draft.form.name) {
                        actions.push(Action::Soundboard(SoundInput::Name(text)));
                    }
                    let emoji = draft.form.emoji_name.as_deref().unwrap_or_default();
                    if let Some(text) = ui.sound_emoji.follow(emoji) {
                        actions.push(Action::Soundboard(SoundInput::Emoji(text)));
                    }
                }
                None => {
                    ui.sound_name = Typed::default();
                    ui.sound_emoji = Typed::default();
                }
            },
            Some(SettingsPage::Roles(page)) => {
                if let Some(text) = ui.role_search.follow(&page.search) {
                    actions.push(Action::Roles(RoleInput::Search(text)));
                }
                if let Some(text) = ui.role_perm_search.follow(&page.permission_search) {
                    actions.push(Action::Roles(RoleInput::PermissionSearch(text)));
                }
                match &page.open {
                    Some(draft) => {
                        if let Some(text) = ui.role_name.follow(&draft.name) {
                            actions.push(Action::Roles(RoleInput::Name(text)));
                        }
                        if let Some(text) = ui
                            .role_emoji
                            .follow(draft.emoji.as_deref().unwrap_or_default())
                        {
                            actions.push(Action::Roles(RoleInput::Emoji(text)));
                        }
                        if let Some(text) = ui.role_member_search.follow(&draft.member_search) {
                            actions.push(Action::Roles(RoleInput::MemberSearch(text)));
                        }
                    }
                    None => {
                        ui.role_name = Typed::default();
                        ui.role_emoji = Typed::default();
                        ui.role_member_search = Typed::default();
                    }
                }
                match &page.adding {
                    Some(adding) => {
                        if let Some(text) = ui.role_add_search.follow(&adding.query) {
                            actions.push(Action::Roles(RoleInput::FindCandidates(text)));
                        }
                    }
                    None => ui.role_add_search = Typed::default(),
                }
            }
            _ => {}
        }
        let typed = core.ownership.as_ref().map(|ownership| match ownership {
            Ownership::Delete(ask) => ask.typed.clone(),
            Ownership::Transfer(ask) => ask.code.clone().unwrap_or_default(),
        });
        match typed {
            Some(typed) => {
                if let Some(text) = ui.ownership.follow(&typed) {
                    actions.push(Action::Ownership(OwnershipInput::Type(text)));
                }
            }
            None => ui.ownership = Typed::default(),
        }
        let urls = pictures(core);
        for action in actions {
            self.client.dispatch(action);
        }
        let urls = self.missing(urls.iter().map(String::as_str));
        self.load(urls);
    }

    /// Escape in the settings: an open dropdown closes, then a dialog over
    /// the page, then the settings (unless they have changes, which nudges
    /// the bar). False when they aren't open.
    pub(crate) fn escape_server_settings(&mut self) -> bool {
        let Some(core) = self.client.state().server_settings.as_ref() else {
            return false;
        };
        if self.server_settings_ui.open.take().is_some() {
            return true;
        }
        let cancel = dialog_cancel(core);
        if cancel.is_none() && self.mobile_detail_back() {
            return true;
        }
        let action = cancel.unwrap_or(Action::CloseServerSettings);
        self.dispatch(action);
        true
    }

    /// The system's file dialog for one of the server's pictures; what's
    /// chosen comes back through the pump.
    pub(crate) fn pick_server_picture(&mut self, kind: ServerPicture) {
        self.ask(crate::dialogs::Ask::Picture(kind));
    }

    /// The system's file dialog for a soundboard audio file; what's chosen
    /// comes back through the pump.
    pub(crate) fn pick_server_sound(&mut self) {
        self.ask(crate::dialogs::Ask::Sound);
    }
}

/// The pictures the open page shows.
fn pictures(core: &ServerSettings) -> Vec<String> {
    let mut urls = Vec::new();
    match &core.page {
        Some(SettingsPage::Profile(page)) => urls.extend(page.icon().0.map(str::to_owned)),
        Some(SettingsPage::BoostPerks(page)) => {
            for kind in [ServerPicture::Banner, ServerPicture::Splash] {
                urls.extend(page.picture(kind).0.map(str::to_owned));
            }
        }
        Some(SettingsPage::Members(page)) => {
            urls.extend(page.on_page().iter().map(|m| m.person.avatar.clone()));
        }
        Some(SettingsPage::Bans(page)) => {
            urls.extend(page.on_page().iter().map(|ban| ban.user.avatar.clone()));
        }
        Some(SettingsPage::Invites(page)) => urls.extend(
            page.invites
                .iter()
                .filter_map(|invite| invite.inviter.as_ref().map(|i| i.avatar.clone())),
        ),
        Some(SettingsPage::AuditLog(page)) => {
            urls.extend(page.actors.iter().map(|(_, user)| user.avatar.clone()));
        }
        Some(SettingsPage::Emoji(page)) => {
            urls.extend(page.emojis.iter().map(|emoji| emoji.picture.clone()));
        }
        Some(SettingsPage::Stickers(page)) => {
            urls.extend(page.stickers.iter().filter_map(|s| s.picture.clone()));
        }
        Some(SettingsPage::Soundboard(page)) => {
            urls.extend(page.sounds.iter().filter_map(|s| s.emoji_picture.clone()));
        }
        Some(SettingsPage::Roles(page)) => {
            for role in &page.original.roles {
                if let Some(icon) = &role.icon {
                    urls.push(icon.clone());
                }
            }
            if let Some(draft) = &page.open
                && let Some(Ok(members)) = &draft.members
            {
                urls.extend(members.iter().map(|m| m.avatar.clone()));
            }
            if let Some(adding) = &page.adding {
                urls.extend(adding.found.iter().map(|m| m.avatar.clone()));
                urls.extend(adding.chosen.iter().map(|m| m.avatar.clone()));
            }
        }
        _ => {}
    }
    urls
}

/// What closes the dialog open over the page, if one is.
fn dialog_cancel(core: &ServerSettings) -> Option<Action> {
    if core.ownership.is_some() {
        return Some(Action::Ownership(OwnershipInput::Cancel));
    }
    match core.page.as_ref()? {
        SettingsPage::Bans(page) if page.open.is_some() => Some(Action::Bans(BanInput::Close)),
        SettingsPage::Invites(page) if page.security.is_some() => {
            Some(Action::Invites(InviteInput::CloseSecurity))
        }
        SettingsPage::Integrations(page) if page.confirm.is_some() => {
            Some(Action::ServerExtra(ServerExtraInput::Cancel))
        }
        SettingsPage::Template(page) if page.confirm => {
            Some(Action::ServerExtra(ServerExtraInput::Cancel))
        }
        SettingsPage::Emoji(page) if page.upload.is_some() => {
            Some(Action::Emoji(EmojiInput::Cancel))
        }
        SettingsPage::Stickers(page) if page.draft.is_some() => {
            Some(Action::Stickers(StickerInput::Cancel))
        }
        SettingsPage::Soundboard(page) if page.confirm.is_some() || page.draft.is_some() => {
            Some(Action::Soundboard(SoundInput::Cancel))
        }
        SettingsPage::Roles(page) if page.confirm.is_some() => {
            Some(Action::Roles(RoleInput::Cancel))
        }
        SettingsPage::Roles(page) if page.adding.is_some() => {
            Some(Action::Roles(RoleInput::CloseAdding))
        }
        _ => None,
    }
}
