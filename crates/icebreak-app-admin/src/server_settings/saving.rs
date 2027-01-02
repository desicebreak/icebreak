//! The server's pictures, and resetting, saving and following a draft.

use super::*;
use icebreak_app_state::state::server_settings::access::AccessPage;
use icebreak_app_state::state::server_settings::community::CommunityPage;

#[doc(hidden)]
pub trait ServerSettingsSaveActions {
    /// Reads a picture chosen for the server: its icon on Server Profile,
    /// its banner or invite background on Boost Perks, once its level
    /// unlocks it.
    fn pick_server_picture(&mut self, kind: ServerPicture, path: PathBuf) -> Vec<Effect>;
    fn server_picture_read(
        &mut self,
        kind: ServerPicture,
        path: PathBuf,
        result: Result<PickedPicture, String>,
    ) -> Vec<Effect>;
    /// Removes the server's icon, banner or invite background, as the
    /// pages' Remove buttons do.
    fn remove_server_picture(&mut self, kind: ServerPicture);
    /// Puts back what Discord has, as the bar's Reset does.
    fn undo_server_settings(&mut self);
    /// Sends what changed, as the bar's Save Changes does.
    fn save_server_settings(&mut self) -> Vec<Effect>;
    /// Discord took the changes, giving the page as it now stands, or
    /// refused them; the draft stays to try again.
    fn server_settings_saved(&mut self, server: String, result: Result<ServerSettingsPage, String>);
    /// A server's settings changed elsewhere, or by this account's save:
    /// the open page takes what its draft didn't change.
    fn server_settings_changed(&mut self, server: String, changed: GuildSettings);
    /// Keeps the open settings to what this account may still change, as
    /// a new snapshot says: they close once it may change nothing, or the
    /// server is gone, and the page follows a name or icon changed
    /// elsewhere that the draft didn't.
    fn follow_server_settings(&mut self) -> Vec<Effect>;
}
impl ServerSettingsSaveActions for Application {
    fn pick_server_picture(&mut self, kind: ServerPicture, path: PathBuf) -> Vec<Effect> {
        let rules = self.settings_rules();
        let creates = self.state.server_settings.as_ref().is_some_and(|settings| {
            self.may(&settings.server, Permission::CreateExpressions)
                || self.may(&settings.server, Permission::ManageExpressions)
        });
        let Some(settings) = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| !settings.saving)
        else {
            return vec![];
        };
        let fits = match (&settings.page, kind) {
            (Some(Page::Profile(_)), ServerPicture::Icon) => true,
            (Some(Page::BoostPerks(page)), ServerPicture::Banner | ServerPicture::Splash) => {
                page.unlocked(kind)
            }
            (Some(Page::Roles(page)), ServerPicture::RoleIcon) => page.icon_editable(&rules),
            (Some(Page::Integrations(page)), ServerPicture::Webhook) => {
                page.editing.is_some() && !page.busy
            }
            (Some(Page::Emoji(page)), ServerPicture::Emoji) => {
                creates
                    && page.upload.is_none()
                    && page.dropped.is_empty()
                    && (page.free(false) > 0 || page.free(true) > 0)
            }
            (Some(Page::Stickers(page)), ServerPicture::Sticker) => page
                .draft
                .as_ref()
                .is_some_and(|draft| draft.editing.is_none() && !draft.saving),
            _ => false,
        };
        if !fits {
            return vec![];
        }
        settings.reading = Some((kind, path.clone()));
        settings.error = None;
        vec![Effect::Backend(Command::Server(
            ServerCommand::ServerPicture { kind, path },
        ))]
    }

    fn server_picture_read(
        &mut self,
        kind: ServerPicture,
        path: PathBuf,
        result: Result<PickedPicture, String>,
    ) -> Vec<Effect> {
        let Some(server) = self
            .state
            .server_settings
            .as_ref()
            .map(|settings| settings.server.clone())
        else {
            return vec![];
        };
        // An animated icon takes level 1, as Discord's ANIMATED_ICON.
        let animated_icon = self.premium_tier(&server) >= 1;
        let Some(settings) = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| settings.reading.as_ref() == Some(&(kind, path.clone())))
        else {
            return vec![];
        };
        settings.reading = None;
        if kind == ServerPicture::Emoji
            && let Some(Page::Emoji(page)) = &settings.page
            && !page.dropped.is_empty()
        {
            return self.dropped_emoji_read(&path, result);
        }
        let picked = match result {
            Ok(picked) => picked,
            Err(error) => {
                match &mut settings.page {
                    Some(Page::Stickers(page)) if page.draft.is_some() => {
                        if let Some(draft) = &mut page.draft {
                            draft.error = Some(error);
                        }
                    }
                    _ => settings.error = Some(error),
                }
                return vec![];
            }
        };
        let gif = picked.mime == "image/gif";
        settings.error = match (&mut settings.page, kind) {
            (Some(Page::Profile(_)), ServerPicture::Icon) if gif && !animated_icon => Some(
                icebreak_text::i18n::tr("An animated icon unlocks at boost level 1.").to_owned(),
            ),
            (Some(Page::Profile(page)), ServerPicture::Icon) => {
                page.icon = PictureEdit::New(picked);
                None
            }
            (Some(Page::BoostPerks(page)), ServerPicture::Banner | ServerPicture::Splash)
                if gif && !page.animated(kind) =>
            {
                Some(
                    match kind {
                        ServerPicture::Banner => "An animated banner unlocks at boost level 3.",
                        _ => "An invite background can't be animated.",
                    }
                    .to_owned(),
                )
            }
            (Some(Page::BoostPerks(page)), ServerPicture::Banner | ServerPicture::Splash) => {
                if let Some(edit) = page.edit(kind) {
                    *edit = PictureEdit::New(picked);
                }
                None
            }
            (Some(Page::Roles(_)), ServerPicture::RoleIcon) if gif => {
                Some(icebreak_text::i18n::tr("A role icon can't be animated.").to_owned())
            }
            (Some(Page::Roles(_)), ServerPicture::RoleIcon)
                if picked.data.len() > ROLE_ICON_LIMIT =>
            {
                Some(icebreak_text::i18n::tr("Role icons must be under 256 KB.").to_owned())
            }
            (Some(Page::Roles(page)), ServerPicture::RoleIcon) => {
                if let Some(draft) = &mut page.open {
                    draft.icon = PictureEdit::New(picked);
                    draft.emoji = None;
                }
                None
            }
            (Some(Page::Integrations(page)), ServerPicture::Webhook) => {
                if let Some(draft) = &mut page.editing {
                    draft.picture = Some(Some(picked));
                }
                None
            }
            // The dialog opens with the picture, named after its file.
            (Some(Page::Emoji(page)), ServerPicture::Emoji) => {
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                page.upload = Some(EmojiUpload {
                    name: emoji_name(&stem),
                    picture: Some(picked),
                    ..EmojiUpload::default()
                });
                None
            }
            (Some(Page::Stickers(page)), ServerPicture::Sticker) => {
                if let Some(draft) = &mut page.draft {
                    draft.file = Some(picked);
                    draft.file_name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned();
                    draft.error = None;
                }
                None
            }
            _ => None,
        };
        vec![]
    }

    fn remove_server_picture(&mut self, kind: ServerPicture) {
        let rules = self.settings_rules();
        let Some(settings) = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| !settings.saving)
        else {
            return;
        };
        if settings
            .reading
            .as_ref()
            .is_some_and(|(reading, _)| *reading == kind)
        {
            settings.reading = None;
        }
        let (edit, kept) = match (&mut settings.page, kind) {
            (Some(Page::Profile(page)), ServerPicture::Icon) => {
                (&mut page.icon, page.original.icon.is_some())
            }
            (Some(Page::BoostPerks(page)), ServerPicture::Banner) => {
                (&mut page.banner, page.original.banner.is_some())
            }
            (Some(Page::BoostPerks(page)), ServerPicture::Splash) => {
                (&mut page.splash, page.original.splash.is_some())
            }
            (Some(Page::Roles(page)), ServerPicture::RoleIcon) => {
                let kept = page
                    .open_role()
                    .is_some_and(|role| role.icon.is_some() || role.unicode_emoji.is_some());
                if !page.icon_editable(&rules) {
                    return;
                }
                let Some(draft) = &mut page.open else {
                    return;
                };
                draft.emoji = None;
                (&mut draft.icon, kept)
            }
            (Some(Page::Integrations(page)), ServerPicture::Webhook) => {
                if let Some(draft) = &mut page.editing {
                    draft.picture = Some(None);
                }
                return;
            }
            _ => return,
        };
        *edit = if kept {
            PictureEdit::Reset
        } else {
            PictureEdit::Keep
        };
    }

    fn undo_server_settings(&mut self) {
        let Some(settings) = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| !settings.saving)
        else {
            return;
        };
        settings.error = None;
        settings.reading = None;
        match &mut settings.page {
            Some(Page::Profile(page)) => page.undo(),
            Some(Page::Tag(page)) => page.undo(),
            Some(Page::Engagement(page)) => {
                *page = EngagementPage::new(page.original.clone()).carry(page.clone());
            }
            Some(Page::BoostPerks(page)) => *page = BoostPage::new(page.original.clone()),
            Some(Page::Roles(page)) => page.undo(),
            Some(Page::AutoMod(page)) => page.undo(),
            Some(Page::Access(page)) => **page = AccessPage::new(page.original.clone()),
            Some(Page::Community(page)) => **page = CommunityPage::new(page.original.clone()),
            Some(
                Page::Emoji(_)
                | Page::Stickers(_)
                | Page::Soundboard(_)
                | Page::Members(_)
                | Page::Invites(_)
                | Page::Integrations(_)
                | Page::Safety(_)
                | Page::AuditLog(_)
                | Page::Bans(_)
                | Page::Template(_),
            )
            | None => {}
        }
    }

    fn save_server_settings(&mut self) -> Vec<Effect> {
        let Some(settings) = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| settings.ready())
        else {
            return vec![];
        };
        let Some(change) = settings.change() else {
            return vec![];
        };
        settings.saving = true;
        settings.error = None;
        vec![Effect::Backend(Command::Server(
            ServerCommand::SaveServerSettings {
                server: settings.server.clone(),
                change: Box::new(change),
            },
        ))]
    }

    fn server_settings_saved(
        &mut self,
        server: String,
        result: Result<ServerSettingsPage, String>,
    ) {
        let Some(settings) = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| settings.saving && settings.server == server)
        else {
            return;
        };
        settings.saving = false;
        match result {
            Ok(ServerSettingsPage::AutoModRule(rule)) => {
                if let Some(Page::AutoMod(page)) = &mut settings.page {
                    page.saved(&rule);
                }
            }
            Ok(page) => {
                let new = Page::new(settings.section, page);
                settings.page = match (new, settings.page.take()) {
                    (Some(Page::Engagement(new)), Some(Page::Engagement(was))) => {
                        Some(Page::Engagement(new.carry(was)))
                    }
                    // The games it offers are as they were.
                    (Some(Page::Profile(mut new)), Some(Page::Profile(was))) => {
                        new.games = was.games;
                        Some(Page::Profile(new))
                    }
                    (Some(Page::Roles(new)), Some(Page::Roles(was))) => {
                        Some(Page::Roles(Box::new((*new).carry(*was))))
                    }
                    (new, _) => new,
                };
            }
            Err(error) => {
                if let Some(Page::Safety(page)) = &mut settings.page {
                    page.choosing = None;
                }
                settings.error = Some(error);
            }
        }
    }

    fn server_settings_changed(&mut self, server: String, changed: GuildSettings) {
        let Some(settings) = self
            .state
            .server_settings
            .as_mut()
            .filter(|settings| settings.server == server && !settings.saving)
        else {
            return;
        };
        match &mut settings.page {
            Some(Page::Engagement(page)) => page.follow(changed),
            Some(Page::BoostPerks(page)) => page.follow(changed),
            Some(Page::Safety(page)) => page.settings = changed,
            Some(Page::Tag(page)) => page.settings = changed,
            Some(Page::Invites(page)) => page.settings = changed,
            Some(Page::Members(page)) => page.settings = Some(Box::new(changed)),
            Some(
                Page::Profile(_)
                | Page::Emoji(_)
                | Page::Stickers(_)
                | Page::Soundboard(_)
                | Page::Roles(_)
                | Page::Integrations(_)
                | Page::AuditLog(_)
                | Page::Access(_)
                | Page::AutoMod(_)
                | Page::Community(_)
                | Page::Bans(_)
                | Page::Template(_),
            )
            | None => {}
        }
    }

    fn follow_server_settings(&mut self) -> Vec<Effect> {
        let Some(server) = self
            .state
            .server_settings
            .as_ref()
            .map(|settings| settings.server.clone())
        else {
            return vec![];
        };
        let sections = self.settings_sections(&server);
        let known = self.state.servers.iter().find(|known| known.id == server);
        let Some(settings) = self.state.server_settings.as_mut() else {
            return vec![];
        };
        let Some(known) = known else {
            self.state.server_settings = None;
            return vec![];
        };
        if !sections.contains(&settings.section) {
            self.state.server_settings = None;
            return vec![];
        }
        if let Some(Page::Profile(page)) = &mut settings.page
            && (page.original.name != known.name || page.original.icon != known.icon)
        {
            page.follow(known.name.clone(), known.icon.clone());
        }
        self.follow_emojis()
    }
}
