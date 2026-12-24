//! The editor of this account's Discord profile, as Discord's client has
//! (the behaviour is in the account area; this file holds the types)

use super::*;
use icebreak_model::chat::Wishlist;
use icebreak_protocol::chat::{OwnProfile, PickedPicture, ProfileChange, ProfilePicture};

/// The longest name, pronouns and bio Discord takes, in characters: a
/// server nickname and a display name alike.
pub const NAME_LIMIT: usize = 32;
pub const PRONOUNS_LIMIT: usize = 40;
pub const BIO_LIMIT: usize = 190;

/// A text of the editor's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileText {
    /// The server nickname, or the display name.
    Name,
    Pronouns,
    Bio,
    /// The main profile's banner colour, as `#rrggbb`.
    Colour,
    /// The main profile's theme colours.
    ThemeTop,
    ThemeBottom,
}

/// What becomes of an avatar or banner.
#[derive(Clone, Debug, Default)]
pub enum PictureEdit {
    /// It stays as Discord has it.
    #[default]
    Keep,
    /// It goes, and the fallback's shows: the main profile's in a server,
    /// Discord's default avatar or none in the main profile.
    Reset,
    New(PickedPicture),
}

/// What the editor held when it last saved, so that what Discord sends back
/// afterwards replaces only what wasn't changed since.
#[derive(Clone, Debug, Default)]
pub struct Sent {
    /// Saving went through; after a failure what Discord sends back is only
    /// what it has, and the editor keeps all that's written.
    pub saved: bool,
    pub name: String,
    pub pronouns: String,
    pub bio: String,
    pub colour: String,
    pub theme: Option<[u32; 2]>,
    pub name_style: Option<icebreak_model::chat::NameStyle>,
    pub tag: Option<Option<String>>,
    /// [`ProfileEditor::picture_edits`] then.
    pub picture_edits: u32,
}

/// A banner colour that isn't one, as written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotAColour;

/// The editor of this account's profile.
#[derive(Clone, Debug, Default)]
pub struct ProfileEditor {
    /// It's edited in Settings' Profiles, which stays open after a save,
    /// rather than on the card over the window, which a save with nothing
    /// to save closes.
    pub page: bool,
    /// The server's id and name, or none for the main profile.
    pub server: Option<String>,
    pub server_name: String,
    /// What Discord has; none while it sends it.
    pub profile: Option<OwnProfile>,
    /// The wishlist its tab shows, asked for when that tab first opens.
    pub wishlist: Wishlist,
    /// As written, starting from the profile.
    pub name: String,
    pub pronouns: String,
    pub bio: String,
    /// The banner colour, as `#rrggbb`, or empty for Discord's default.
    pub colour: String,
    /// The theme colours and name colours as written, the name's font, and
    /// what Discord has of them, taken from the account's profile when it comes.
    pub theme_top: String,
    pub theme_bottom: String,
    pub name_font: Option<u8>,
    pub name_effect: u8,
    pub name_colours: Vec<u32>,
    pub kept_theme: Option<[u32; 2]>,
    pub kept_style: Option<icebreak_model::chat::NameStyle>,
    pub look_loaded: bool,
    /// The server tag chosen: none while it stays as it is, then the server's
    /// id, or none for no tag.
    pub chosen_tag: Option<Option<String>>,
    /// The server tag last saved here, which is no longer a change.
    pub kept_tag: Option<Option<String>>,
    /// Saved, or failed part way, and waiting for what Discord now has.
    pub refreshing: bool,
    /// What the last save sent.
    pub sent: Option<Sent>,
    /// How many times a picture was chosen, reset or put back, which says
    /// whether one changed since the save.
    pub picture_edits: u32,
    pub avatar: PictureEdit,
    pub banner: PictureEdit,
    /// A picture being read, for the avatar or the banner.
    pub reading: Option<(ProfilePicture, PathBuf)>,
    /// Whether this account may change its nickname in the server.
    pub may_rename: bool,
    /// This account's Nitro, as `premium_type` gives it: 0 for none.
    pub premium: u8,
    pub saving: bool,
    pub error: Option<String>,
}

impl ProfileEditor {
    /// Waiting for Discord to send the profile.
    pub fn loading(&self) -> bool {
        self.profile.is_none() && self.error.is_none()
    }

    /// Asks Discord for the wishlist the profile says it has. Without a
    /// profile yet it stays loading, for [`Application::own_profile_loaded`];
    /// a profile without a wishlist has an empty one.
    pub fn ask_wishlist(&mut self) -> Vec<Effect> {
        let Some(profile) = self.profile.as_ref() else {
            self.wishlist = if self.loading() {
                Wishlist::Loading
            } else {
                Wishlist::Failed
            };
            return vec![];
        };
        let Some(place) = profile.fallback.wishlist_place.as_ref() else {
            self.wishlist = Wishlist::Loaded(Vec::new());
            return vec![];
        };
        let id = place.id.clone();
        self.wishlist = Wishlist::Loading;
        vec![Effect::Backend(Command::People(PeopleCommand::Wishlist {
            id,
        }))]
    }

    /// It edits the main profile, not one server's.
    pub fn main(&self) -> bool {
        self.server.is_none()
    }

    /// Whether this account has Nitro itself, not Basic or Classic, which a
    /// banner and a server's avatar and bio take: Discord's client checks
    /// `canUsePremiumProfileCustomization`.
    pub fn nitro(&self) -> bool {
        self.premium == 2
    }

    /// Whether it may set an animated avatar, which Classic may too.
    pub fn animated(&self) -> bool {
        matches!(self.premium, 1 | 2)
    }

    /// Whether this account may change a text. Discord shows the banner
    /// colour only without Nitro, which sets a banner instead.
    pub fn may_write(&self, field: ProfileText) -> bool {
        match field {
            ProfileText::Name => self.main() || self.may_rename,
            ProfileText::Pronouns => true,
            ProfileText::Bio => self.main() || self.nitro(),
            ProfileText::Colour => self.main() && !self.nitro(),
            ProfileText::ThemeTop | ProfileText::ThemeBottom => self.main() && self.nitro(),
        }
    }

    /// Whether this account may change a picture.
    pub fn may_picture(&self, kind: ProfilePicture) -> bool {
        match kind {
            ProfilePicture::Avatar => self.main() || self.nitro(),
            ProfilePicture::Banner => self.nitro(),
        }
    }

    /// The avatar or banner as it would be saved: its address, a new one's
    /// preview, or neither when the fallback's shows.
    pub fn picture(&self, kind: ProfilePicture) -> (Option<&str>, Option<&Arc<Picture>>) {
        let (edit, kept) = match kind {
            ProfilePicture::Avatar => (
                &self.avatar,
                self.profile.as_ref().and_then(|p| p.avatar.as_deref()),
            ),
            ProfilePicture::Banner => (
                &self.banner,
                self.profile.as_ref().and_then(|p| p.banner.as_deref()),
            ),
        };
        match edit {
            PictureEdit::Keep => (kept, None),
            PictureEdit::Reset => (None, None),
            PictureEdit::New(picked) => (None, Some(&picked.preview)),
        }
    }

    /// Whether there's an avatar or banner to reset or remove, as it stands
    /// or as chosen.
    pub fn resettable(&self, kind: ProfilePicture) -> bool {
        let (kept, new) = self.picture(kind);
        kept.is_some() || new.is_some()
    }

    /// The banner colour as written: none for Discord's default, and an
    /// error when it isn't a colour.
    pub fn accent(&self) -> Result<Option<u32>, NotAColour> {
        parse_colour(&self.colour)
    }

    /// The theme as written: none when both are empty; one colour alone is
    /// used for both.
    pub fn theme(&self) -> Result<Option<[u32; 2]>, NotAColour> {
        let (top, bottom) = (
            parse_colour(&self.theme_top)?,
            parse_colour(&self.theme_bottom)?,
        );
        Ok(match (top, bottom) {
            (Some(top), Some(bottom)) => Some([top, bottom]),
            (Some(one), None) | (None, Some(one)) => Some([one, one]),
            (None, None) => None,
        })
    }

    /// The name style as chosen: none with no font, effect or colour.
    pub fn name_style(&self) -> Option<icebreak_model::chat::NameStyle> {
        self.name_font.map(|font| {
            icebreak_model::chat::NameStyle::new(
                font,
                self.name_effect.max(1),
                if self.name_colours.is_empty() {
                    &[0]
                } else {
                    &self.name_colours
                },
            )
        })
    }

    /// Takes the theme and name style from the account's profile, once.
    pub fn fill_look(&mut self, profile: &icebreak_model::chat::Profile) {
        if self.look_loaded {
            return;
        }
        self.look_loaded = true;
        self.kept_theme = profile.theme;
        self.kept_style = profile.style.as_deref().copied();
        self.reset_look();
    }

    /// Puts the theme and name style back as Discord has them.
    pub fn reset_look(&mut self) {
        let [top, bottom] = self
            .kept_theme
            .map_or([None, None], |[top, bottom]| [Some(top), Some(bottom)]);
        self.theme_top = colour_text(top);
        self.theme_bottom = colour_text(bottom);
        let style = self.kept_style.as_ref();
        self.name_font = style.map(|style| style.font);
        self.name_effect = style.map_or(1, |style| style.effect);
        self.name_colours = style.map_or_else(Vec::new, |style| style.colors().to_vec());
    }

    /// How many more characters the bio takes, fewer than none when it's too
    /// long. A custom emoji counts as its name, as it's typed, not as the
    /// longer mark it's sent as; and a bio Discord holds isn't too long,
    /// however it counted that one.
    pub fn bio_left(&self) -> i64 {
        let kept = self.profile.as_ref().map_or(0, |own| bio_length(&own.bio));
        BIO_LIMIT.max(kept) as i64 - bio_length(&self.bio) as i64
    }

    /// A text that's longer than Discord takes.
    pub fn too_long(&self) -> Option<ProfileText> {
        [
            (ProfileText::Name, &self.name, NAME_LIMIT),
            (ProfileText::Pronouns, &self.pronouns, PRONOUNS_LIMIT),
        ]
        .into_iter()
        .find(|(_, text, limit)| text.chars().count() > *limit)
        .map(|(field, _, _)| field)
        .or_else(|| (self.bio_left() < 0).then_some(ProfileText::Bio))
    }

    /// What saving would change; none when nothing does.
    pub fn change(&self) -> Option<ProfileChange> {
        if self.refreshing {
            return None;
        }
        let profile = self.profile.as_ref()?;
        let text = |field: ProfileText, written: &str, kept: &str| {
            let written = written.trim();
            (self.may_write(field) && written != kept).then(|| written.to_owned())
        };
        let picture = |kind: ProfilePicture, edit: &PictureEdit, kept: &Option<String>| {
            let change = match edit {
                PictureEdit::Keep => None,
                PictureEdit::Reset => kept.is_some().then_some(None),
                PictureEdit::New(picked) => Some(Some(picked.clone())),
            };
            change.filter(|_| self.may_picture(kind))
        };
        let change = ProfileChange {
            name: text(ProfileText::Name, &self.name, &profile.name),
            pronouns: text(ProfileText::Pronouns, &self.pronouns, &profile.pronouns),
            bio: text(ProfileText::Bio, &self.bio, &profile.bio),
            avatar: picture(ProfilePicture::Avatar, &self.avatar, &profile.avatar),
            banner: picture(ProfilePicture::Banner, &self.banner, &profile.banner),
            primary_server: self
                .chosen_tag
                .clone()
                .filter(|chosen| self.main() && Some(chosen) != self.kept_tag.as_ref()),
            theme: self
                .theme()
                .ok()
                .filter(|theme| self.may_write(ProfileText::ThemeTop) && *theme != self.kept_theme),
            name_style: {
                let style = self.name_style();
                (self.may_write(ProfileText::ThemeTop) && style != self.kept_style).then_some(style)
            },
            accent: self
                .accent()
                .ok()
                .filter(|accent| self.may_write(ProfileText::Colour) && *accent != profile.accent),
        };
        let some = change.name.is_some()
            || change.pronouns.is_some()
            || change.bio.is_some()
            || change.avatar.is_some()
            || change.banner.is_some()
            || change.accent.is_some()
            || change.theme.is_some()
            || change.primary_server.is_some()
            || change.name_style.is_some();
        some.then_some(change)
    }
}

/// A bio's length, each custom emoji's `<:name:id>` as `:name:`.
fn bio_length(bio: &str) -> usize {
    let mut length = bio.chars().count();
    for (at, _) in bio.match_indices('<') {
        let rest = &bio[at + 1..];
        let Some(end) = rest.find('>') else {
            break;
        };
        let mark = &rest[..end];
        let animated = mark.starts_with('a');
        let Some((name, id)) = mark
            .strip_prefix('a')
            .unwrap_or(mark)
            .strip_prefix(':')
            .and_then(|named| named.split_once(':'))
        else {
            continue;
        };
        let named = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
        if named && !id.is_empty() && id.bytes().all(|digit| digit.is_ascii_digit()) {
            length -= id.len() + 2 + usize::from(animated);
        }
    }
    length
}

/// A colour as written, as `#rgb` or `#rrggbb`: none when empty.
/// A colour as written, `#rrggbb`, `#rgb` or either without the `#`;
/// none for nothing written.
pub fn parse_colour(text: &str) -> Result<Option<u32>, NotAColour> {
    let colour = text.trim();
    if colour.is_empty() {
        return Ok(None);
    }
    let hex = colour.strip_prefix('#').unwrap_or(colour);
    let hex = match hex.len() {
        3 => hex.chars().flat_map(|digit| [digit, digit]).collect(),
        6 => hex.to_owned(),
        _ => return Err(NotAColour),
    };
    u32::from_str_radix(&hex, 16)
        .map(Some)
        .map_err(|_| NotAColour)
}

/// A colour as the editor writes it.
pub fn colour_text(accent: Option<u32>) -> String {
    accent
        .map(|accent| format!("#{accent:06x}"))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bio_counts_custom_emoji_by_name() {
        assert_eq!(bio_length("hi"), 2);
        assert_eq!(bio_length("<:wave:123456789012345678>"), ":wave:".len());
        assert_eq!(bio_length("a <a:hop:12> b"), "a :hop: b".len());
        // Neither a mention, a time nor a stray bracket is one.
        for plain in ["<@123>", "<t:123:R>", "1 < 2", "<:x:y>", "<::1>"] {
            assert_eq!(bio_length(plain), plain.chars().count(), "{plain}");
        }
    }

    #[test]
    fn a_bio_discord_holds_is_never_too_long() {
        let mut editor = ProfileEditor {
            profile: Some(OwnProfile {
                bio: "x".repeat(211),
                ..Default::default()
            }),
            bio: "x".repeat(211),
            ..Default::default()
        };
        assert_eq!((editor.bio_left(), editor.too_long()), (0, None));
        editor.bio.push('x');
        assert_eq!(editor.too_long(), Some(ProfileText::Bio));
        editor.profile = None;
        editor.bio = "x".repeat(BIO_LIMIT);
        assert_eq!((editor.bio_left(), editor.too_long()), (0, None));
    }
}
