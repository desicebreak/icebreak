//! The editor of this account's Discord profile, as Discord's client has
//! it in two places: the main profile, from Edit Profile, with a display
//! name, pronouns, avatar, bio and a banner colour anyone may set and a
//! banner that takes Nitro; and the profile in one server, from a server's
//! "Edit server profile", with a nickname and pronouns anyone may set and
//! an avatar, banner and bio that take Nitro. A server's, and the main
//! one from Settings' Profiles, are edited in that page; the card's Edit
//! Profile edits the main one over the window. See "Editing one's profile"
//! in docs/discord/people.md.

use crate::application::account::prelude::*;
use crate::application::state::profile_editor::*;
use crate::application::*;
use crate::chat::{OwnProfile, Permission, PickedPicture, ProfileChange, ProfilePicture, Wishlist};

#[doc(hidden)]
pub trait ProfileEditorActions {
    /// Opens the editor of this account's main profile, as Edit Profile
    /// does, and asks Discord for it; `page` has Settings' Profiles show it.
    fn edit_profile(&mut self, page: bool) -> Vec<Effect>;
    /// Opens the editor of this account's profile in a Discord server, by
    /// its server id or one of its channels' room ids, in Settings'
    /// Profiles, and asks Discord for the profile.
    fn edit_server_profile(&mut self, place: String) -> Vec<Effect>;
    /// Opens the editor's wishlist tab: asks Discord the first time, and again
    /// after a failure. While the profile is still on its way, that waits for
    /// it, which says where the wishlist is.
    fn open_wishlist(&mut self) -> Vec<Effect>;
    fn wishlist_loaded(&mut self, id: &str, wishlist: Wishlist);
    fn own_profile_loaded(
        &mut self,
        server: Option<String>,
        result: Result<OwnProfile, String>,
    ) -> Vec<Effect>;
    /// Sets the name style its window chose; Discord's usual font with its
    /// usual white is no style at all. Colours are hex, joined by commas.
    fn choose_name_style(&mut self, font: u8, effect: u8, colours: &str);
    /// Picks the server whose tag to wear; an empty id for no tag.
    fn choose_server_tag(&mut self, server: String);
    fn write_profile(&mut self, field: ProfileText, text: String);
    /// Reads a picture chosen for the avatar or banner.
    fn pick_profile_picture(&mut self, kind: ProfilePicture, path: PathBuf) -> Vec<Effect>;
    fn profile_picture_read(
        &mut self,
        kind: ProfilePicture,
        path: PathBuf,
        result: Result<PickedPicture, String>,
    );
    /// Goes back to the fallback's avatar or banner, as Discord's Reset
    /// Avatar in a server and Remove Avatar in the main profile do.
    fn reset_profile_picture(&mut self, kind: ProfilePicture);
    /// Puts back what Discord has, dropping a picture being read.
    fn undo_profile_edits(&mut self);
    fn save_profile(&mut self) -> Vec<Effect>;
    fn profile_saved(&mut self, server: Option<String>, result: Result<(), String>) -> Vec<Effect>;
    /// Opens Discord's Nitro page, from the editor's offer.
    fn unlock_nitro(&self) -> Vec<Effect>;
}

trait ProfileEditorHelpers {
    /// This account's Nitro, as `premium_type` gives it: 0 for none.
    fn premium_type(&self) -> u8;
}

/// Where Discord's client sends someone to get Nitro.
const NITRO_PAGE: &str = "https://discord.com/nitro";
impl ProfileEditorActions for Application {
    fn edit_profile(&mut self, page: bool) -> Vec<Effect> {
        if self.state.discord_user.is_none() {
            return vec![];
        }
        self.state.profile_editor_changed();
        self.state.profile_editor = Some(ProfileEditor {
            page,
            premium: self.premium_type(),
            ..Default::default()
        });
        // The theme and name style come with the profile it reads.
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::OwnProfile { server: None },
        ))]
    }

    fn edit_server_profile(&mut self, place: String) -> Vec<Effect> {
        let guild = discord::parse_server(&place)
            .or_else(|| discord::parse_room(&place).map(|(guild, _)| guild));
        let Some(server) = guild.map(discord::server_id) else {
            return vec![];
        };
        if !self
            .tap_menu_choices(&server)
            .contains(&MenuChoice::EditServerProfile)
        {
            return vec![];
        }
        let server_name = self
            .state
            .servers
            .iter()
            .find(|known| known.id == server)
            .map(|known| known.name.clone())
            .unwrap_or_default();
        self.state.profile_editor_changed();
        self.state.profile_editor = Some(ProfileEditor {
            page: true,
            may_rename: self.may(&server, Permission::ChangeNickname)
                || self.may(&server, Permission::ManageNicknames),
            premium: self.premium_type(),
            server: Some(server.clone()),
            server_name,
            ..Default::default()
        });
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::OwnProfile {
                server: Some(server),
            },
        ))]
    }

    fn open_wishlist(&mut self) -> Vec<Effect> {
        let Some(editor) = self.state.edited_profile() else {
            return vec![];
        };
        match editor.wishlist {
            Wishlist::Unasked | Wishlist::Failed | Wishlist::Hidden => editor.ask_wishlist(),
            Wishlist::Loading | Wishlist::Loaded(_) => vec![],
        }
    }

    fn wishlist_loaded(&mut self, id: &str, wishlist: Wishlist) {
        self.profile_wishlist_loaded(id, &wishlist);
        let Some(editor) = self.state.edited_profile() else {
            return;
        };
        let asked = editor
            .profile
            .as_ref()
            .and_then(|profile| profile.fallback.wishlist_place.as_ref())
            .is_some_and(|place| place.id == id);
        if asked {
            editor.wishlist = wishlist;
        }
    }

    fn own_profile_loaded(
        &mut self,
        server: Option<String>,
        result: Result<OwnProfile, String>,
    ) -> Vec<Effect> {
        let Some(editor) = self
            .state
            .edited_profile()
            .filter(|editor| editor.server == server && (editor.loading() || editor.refreshing))
        else {
            return vec![];
        };
        let refreshed = std::mem::take(&mut editor.refreshing);
        // After a save, what was written since stays, and so does all that's
        // written when the save failed part way.
        let sent = if refreshed { editor.sent.take() } else { None };
        let unchanged = |written: &str, sent: Option<&str>| match sent {
            None => !refreshed,
            Some(sent) => written == sent,
        };
        let kept = sent.as_ref().filter(|sent| sent.saved);
        if kept.is_some_and(|sent| sent.picture_edits == editor.picture_edits) {
            editor.avatar = PictureEdit::Keep;
            editor.banner = PictureEdit::Keep;
        }
        match result {
            // What was saved stays in the editor if it can't be read back.
            Err(error) if refreshed => {
                tracing::warn!(error, "could not read back the saved profile");
            }
            Ok(profile) => {
                if unchanged(&editor.name, kept.map(|sent| sent.name.as_str())) {
                    editor.name.clone_from(&profile.name);
                }
                if unchanged(&editor.pronouns, kept.map(|sent| sent.pronouns.as_str())) {
                    editor.pronouns.clone_from(&profile.pronouns);
                }
                if unchanged(&editor.bio, kept.map(|sent| sent.bio.as_str())) {
                    editor.bio.clone_from(&profile.bio);
                }
                if unchanged(&editor.colour, kept.map(|sent| sent.colour.as_str())) {
                    editor.colour = colour_text(profile.accent);
                }
                // The theme and name style are the main profile's, which is
                // the fallback in a server.
                editor.fill_look(&profile.fallback);
                let mut profile = profile;
                // Read back after a save, its board keeps the names it has.
                if let Some(old) = editor
                    .profile
                    .as_mut()
                    .map(|old| &mut old.fallback)
                    .filter(|old| same_board(old, &profile.fallback))
                {
                    keep_board(&mut profile.fallback, old);
                }
                editor.profile = Some(profile);
            }
            Err(error) => editor.error = Some(error),
        }
        let mut effects = vec![];
        // The board's games are named once, as the full profile's are.
        if let Some(fallback) = editor
            .profile
            .as_mut()
            .map(|profile| &mut profile.fallback)
            .filter(|fallback| !fallback.board_asked && names_games(&fallback.widgets))
        {
            fallback.board_asked = true;
            effects.push(Effect::Backend(Command::Discord(
                DiscordCommand::ProfileBoard {
                    user: fallback.id.clone(),
                    widgets: fallback.widgets.clone(),
                },
            )));
        }
        // The tab opened before the profile came, so its asking is due.
        if !refreshed && editor.wishlist == Wishlist::Loading {
            effects.extend(editor.ask_wishlist());
        }
        effects
    }

    fn choose_name_style(&mut self, font: u8, effect: u8, colours: &str) {
        let Some(editor) = self.state.edited_profile() else {
            return;
        };
        let colours: Vec<u32> = colours
            .split(',')
            .filter_map(|colour| parse_colour(colour).ok().flatten())
            .collect();
        if font == 11 && effect <= 1 && colours == [0xf0_f0_f2] {
            editor.name_font = None;
            editor.name_effect = 1;
            editor.name_colours.clear();
        } else {
            editor.name_font = Some(font);
            editor.name_effect = effect.max(1);
            editor.name_colours = colours;
        }
    }

    fn choose_server_tag(&mut self, server: String) {
        if let Some(editor) = self.state.edited_profile() {
            editor.chosen_tag = Some(Some(server).filter(|server| !server.is_empty()));
        }
    }

    fn write_profile(&mut self, field: ProfileText, text: String) {
        if let Some(editor) = self.state.edited_profile() {
            *match field {
                ProfileText::Name => &mut editor.name,
                ProfileText::Pronouns => &mut editor.pronouns,
                ProfileText::Bio => &mut editor.bio,
                ProfileText::Colour => &mut editor.colour,
                ProfileText::ThemeTop => &mut editor.theme_top,
                ProfileText::ThemeBottom => &mut editor.theme_bottom,
            } = text;
        }
    }

    fn pick_profile_picture(&mut self, kind: ProfilePicture, path: PathBuf) -> Vec<Effect> {
        let Some(editor) = self.state.edited_profile().filter(|editor| {
            editor.may_picture(kind) && editor.profile.is_some() && !editor.saving
        }) else {
            return vec![];
        };
        editor.reading = Some((kind, path.clone()));
        editor.error = None;
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::ProfilePicture { kind, path },
        ))]
    }

    fn profile_picture_read(
        &mut self,
        kind: ProfilePicture,
        path: PathBuf,
        result: Result<PickedPicture, String>,
    ) {
        let Some(editor) = self.state.edited_profile().filter(|editor| {
            editor
                .reading
                .as_ref()
                .is_some_and(|reading| *reading == (kind, path.clone()))
        }) else {
            return;
        };
        editor.reading = None;
        match result {
            // Discord's client offers Nitro instead of an animated avatar.
            Ok(picked)
                if kind == ProfilePicture::Avatar
                    && picked.mime == "image/gif"
                    && !editor.animated() =>
            {
                editor.error = Some("An animated avatar takes Nitro.".into());
            }
            Ok(picked) => {
                editor.picture_edits += 1;
                match kind {
                    ProfilePicture::Avatar => editor.avatar = PictureEdit::New(picked),
                    ProfilePicture::Banner => editor.banner = PictureEdit::New(picked),
                }
            }
            Err(error) => editor.error = Some(error),
        }
    }

    fn reset_profile_picture(&mut self, kind: ProfilePicture) {
        let Some(editor) = self
            .state
            .edited_profile()
            .filter(|editor| editor.may_picture(kind))
        else {
            return;
        };
        let kept = editor.profile.as_ref().and_then(|profile| match kind {
            ProfilePicture::Avatar => profile.avatar.as_ref(),
            ProfilePicture::Banner => profile.banner.as_ref(),
        });
        let edit = if kept.is_some() {
            PictureEdit::Reset
        } else {
            PictureEdit::Keep
        };
        editor.picture_edits += 1;
        match kind {
            ProfilePicture::Avatar => editor.avatar = edit,
            ProfilePicture::Banner => editor.banner = edit,
        }
    }

    fn undo_profile_edits(&mut self) {
        let Some(editor) = self.state.edited_profile().filter(|editor| !editor.saving) else {
            return;
        };
        let Some(profile) = &editor.profile else {
            return;
        };
        editor.name.clone_from(&profile.name);
        editor.pronouns.clone_from(&profile.pronouns);
        editor.bio.clone_from(&profile.bio);
        editor.colour = colour_text(profile.accent);
        editor.reset_look();
        editor.chosen_tag = None;
        editor.avatar = PictureEdit::Keep;
        editor.banner = PictureEdit::Keep;
        editor.picture_edits += 1;
        editor.reading = None;
        editor.error = None;
    }

    fn save_profile(&mut self) -> Vec<Effect> {
        let Some(editor) = self
            .state
            .edited_profile()
            .filter(|editor| !editor.saving && editor.reading.is_none())
        else {
            return vec![];
        };
        if editor.too_long().is_some()
            || (editor.may_write(ProfileText::Colour) && editor.accent().is_err())
            || (editor.may_write(ProfileText::ThemeTop) && editor.theme().is_err())
        {
            return vec![];
        }
        let Some(change) = editor.change() else {
            // Nothing to save closes the card's, as nothing changed; the
            // page stays.
            if !editor.page {
                self.state.profile_editor_changed();
                self.state.profile_editor = None;
            }
            return vec![];
        };
        editor.saving = true;
        editor.error = None;
        editor.sent = Some(Sent {
            saved: false,
            name: editor.name.clone(),
            pronouns: editor.pronouns.clone(),
            bio: editor.bio.clone(),
            colour: editor.colour.clone(),
            theme: editor.theme().ok().flatten(),
            name_style: editor.name_style(),
            tag: editor.chosen_tag.clone(),
            picture_edits: editor.picture_edits,
        });
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::SaveProfile {
                server: editor.server.clone(),
                change: Box::new(change),
            },
        ))]
    }

    fn profile_saved(&mut self, server: Option<String>, result: Result<(), String>) -> Vec<Effect> {
        let Some(editor) = self
            .state
            .edited_profile()
            .filter(|editor| editor.saving && editor.server == server)
        else {
            return vec![];
        };
        editor.saving = false;
        editor.refreshing = true;
        let sent = editor.sent.get_or_insert_default();
        match result {
            // It stays open, with nothing left to save. A server member's
            // change comes back with GUILD_MEMBER_UPDATE, the main profile's
            // name and avatar with USER_UPDATE; the rest, its tag, name style
            // and theme among them, shows in the profile, fetched again. What
            // was written since the save stays a change.
            Ok(()) => {
                sent.saved = true;
                let sent = sent.clone();
                editor.error = None;
                editor.kept_tag.clone_from(&sent.tag);
                editor.kept_theme = sent.theme;
                editor.kept_style = sent.name_style;
                if let Some(profile) = editor.profile.as_mut() {
                    sent.name.trim().clone_into(&mut profile.name);
                    sent.pronouns.trim().clone_into(&mut profile.pronouns);
                    sent.bio.trim().clone_into(&mut profile.bio);
                    profile.accent = parse_colour(&sent.colour).ok().flatten();
                }
            }
            // A save is up to three requests, and those before the one that
            // failed went through. What Discord now has is asked for again,
            // as in the kept profiles, which the service dropped; the editor
            // keeps all that's written, so what didn't go through is still a
            // change.
            Err(error) => editor.error = Some(error),
        }
        // The save dropped the profile the service kept. The main profile's
        // answer fills the account's card too, so it shows what was saved,
        // with no second request; Discord's client also asks no more.
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::OwnProfile { server },
        ))]
    }

    fn unlock_nitro(&self) -> Vec<Effect> {
        if self.state.profile_editor.is_none() {
            return vec![];
        }
        vec![Effect::OpenPage(NITRO_PAGE.into())]
    }
}

impl ProfileEditorHelpers for Application {
    fn premium_type(&self) -> u8 {
        #[cfg(feature = "discord")]
        if let Some(account) = self
            .discord
            .as_ref()
            .and_then(|snapshot| snapshot.account.as_ref())
        {
            return account.premium_type;
        }
        0
    }
}
