//! Server Profile: the server's name, icon, banner, traits, description,
//! games and who may see it, as Discord's
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use crate::state::PictureEdit;
use icebreak_protocol::chat::{
    ServerGame, ServerProfile, ServerSettingsChange, ServerTrait, VISIBILITY_PRIVATE,
    VISIBILITY_PUBLIC,
};

/// The longest name and description Discord takes, in characters, and the
/// shortest name.
pub const NAME_LIMIT: usize = 100;
pub const NAME_LEAST: usize = 2;
pub const DESCRIPTION_LIMIT: usize = 300;
/// The most traits and games a profile has.
pub const TRAITS: usize = 5;
pub const GAMES_LIMIT: usize = 20;

/// The banner colours Discord's client offers.
pub const BANNER_COLORS: [u32; 10] = [
    0x201514, 0xff1c90, 0xe81d1e, 0xe86e1d, 0xe8c02f, 0x71368a, 0x029ffc, 0x4fe2ca, 0x406601,
    0x272727,
];

/// A text of a settings page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsText {
    Name,
    Description,
    /// A trait's words, by its place.
    Trait(usize),
}

/// What's done on Server Profile beside its texts and icon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileInput {
    /// Choose the banner's colour.
    Banner(u32),
    /// Give a trait, by its place, an emoji, or take it off.
    TraitEmoji(usize, Option<String>),
    /// Add a game to those the server plays, or take it out.
    Game(String),
    /// Look for games by name; nothing typed shows the members' again.
    FindGames(String),
    TogglePrivate,
}

/// The games Server Profile offers, which come after the page opens.
#[derive(Clone, Debug, Default)]
pub struct ProfileGames {
    /// What the members play most, by application id, or why Discord
    /// didn't say; none while it's asked.
    pub top: Option<Result<Vec<String>, String>>,
    /// Every game named so far.
    pub known: Vec<ServerGame>,
    /// What's typed in the search, and what it found; none while it looks. A
    /// query's games stay until those of the next one come.
    pub query: String,
    pub found: Option<Result<Vec<String>, String>>,
}

impl ProfileGames {
    pub fn game(&self, id: &str) -> Option<&ServerGame> {
        self.known.iter().find(|game| game.id == id)
    }

    /// Whether games are looked for by name.
    pub fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    /// The games shown to choose from: a search's, or the members'.
    pub fn offered(&self) -> &[String] {
        let shown = if self.searching() {
            &self.found
        } else {
            &self.top
        };
        match shown {
            Some(Ok(ids)) => ids,
            _ => &[],
        }
    }

    /// The covers of the games shown.
    pub fn covers(&self) -> impl Iterator<Item = &str> {
        self.offered()
            .iter()
            .filter_map(|id| self.game(id)?.cover.as_deref())
    }

    /// Takes what games are called, each once, and a cover for one without.
    pub fn learn(&mut self, games: Vec<ServerGame>) {
        for game in games {
            match self.known.iter_mut().find(|known| known.id == game.id) {
                Some(known) if known.cover.is_none() => known.cover = game.cover,
                Some(_) => {}
                None => self.known.push(game),
            }
        }
    }
}

/// Server Profile, with its draft.
#[derive(Clone, Debug)]
pub struct ProfilePage {
    /// What Discord has.
    pub original: ServerProfile,
    pub name: String,
    pub description: String,
    pub icon: PictureEdit,
    pub banner: Option<u32>,
    /// A place for each trait there may be, those not written empty.
    pub traits: [ServerTrait; TRAITS],
    pub chosen: Vec<String>,
    pub private: bool,
    pub games: ProfileGames,
}

impl ProfilePage {
    pub fn new(original: ServerProfile) -> Self {
        let mut traits = original.traits.iter().cloned();
        Self {
            name: original.name.clone(),
            description: original.description.clone(),
            icon: PictureEdit::Keep,
            banner: original.banner,
            traits: std::array::from_fn(|_| traits.next().unwrap_or_default()),
            chosen: original.games.clone(),
            private: original.visibility == VISIBILITY_PRIVATE,
            games: ProfileGames::default(),
            original,
        }
    }

    pub fn write(&mut self, field: SettingsText, text: String) {
        match field {
            SettingsText::Name => self.name = text,
            SettingsText::Description => self.description = text,
            SettingsText::Trait(at) => {
                if let Some(known) = self.traits.get_mut(at) {
                    known.label = text;
                }
            }
        }
    }

    pub fn undo(&mut self) {
        let games = std::mem::take(&mut self.games);
        *self = Self {
            games,
            ..Self::new(std::mem::take(&mut self.original))
        };
    }

    /// Takes a name or icon changed elsewhere, unless the draft changed it.
    pub fn follow(&mut self, name: String, icon: Option<String>) {
        if self.name == self.original.name {
            self.name.clone_from(&name);
        }
        self.original.name = name;
        self.original.icon = icon;
    }

    /// The icon as it would be saved: its address, a new one's preview, or
    /// neither.
    pub fn icon(&self) -> (Option<&str>, Option<&Arc<Picture>>) {
        match &self.icon {
            PictureEdit::Keep => (self.original.icon.as_deref(), None),
            PictureEdit::Reset => (None, None),
            PictureEdit::New(picked) => (None, Some(&picked.preview)),
        }
    }

    /// The traits as they'd be saved: those with anything in them.
    pub fn written_traits(&self) -> impl Iterator<Item = ServerTrait> {
        self.traits
            .iter()
            .filter(|known| known.emoji.is_some() || !known.label.trim().is_empty())
            .map(|known| ServerTrait {
                emoji: known.emoji.clone(),
                label: known.label.trim().to_owned(),
            })
    }

    /// Adds a game, unless there are as many as there may be, or takes it
    /// out.
    pub fn toggle_game(&mut self, id: String) {
        if let Some(at) = self.chosen.iter().position(|known| *known == id) {
            self.chosen.remove(at);
        } else if self.chosen.len() < GAMES_LIMIT {
            self.chosen.push(id);
        }
    }

    /// Why the draft can't be saved as it is: a name too short or long, a
    /// description too long, or a trait without words, as Discord's client
    /// says it.
    pub fn problem(&self) -> Option<String> {
        let name = self.name.trim().chars().count();
        if !(NAME_LEAST..=NAME_LIMIT).contains(&name) {
            return Some(format!(
                "The server name must be between {NAME_LEAST} and {NAME_LIMIT} characters."
            ));
        }
        if self.written_traits().any(|known| known.label.is_empty()) {
            return Some("A trait needs a word or two beside its emoji.".to_owned());
        }
        let description = self.description.trim().chars().count();
        (description > DESCRIPTION_LIMIT)
            .then(|| format!("The description can be up to {DESCRIPTION_LIMIT} characters."))
    }

    /// What saving would change; none when nothing does.
    pub fn change(&self) -> Option<ServerSettingsChange> {
        let old = &self.original;
        let text = |written: &str, kept: &str| {
            let written = written.trim();
            (written != kept).then(|| written.to_owned())
        };
        let name = text(&self.name, &old.name);
        let description = text(&self.description, &old.description);
        let icon = match &self.icon {
            PictureEdit::Keep => None,
            PictureEdit::Reset => old.icon.is_some().then_some(None),
            PictureEdit::New(picked) => Some(Some(picked.clone())),
        };
        let banner = self.banner.filter(|_| self.banner != old.banner);
        let traits = (!self.written_traits().eq(old.traits.iter().cloned()))
            .then(|| self.written_traits().collect());
        let games = (self.chosen != old.games).then(|| self.chosen.clone());
        // Made public again, it doesn't start taking applications.
        let visibility =
            (self.private != (old.visibility == VISIBILITY_PRIVATE)).then_some(if self.private {
                VISIBILITY_PRIVATE
            } else {
                VISIBILITY_PUBLIC
            });
        let some = name.is_some()
            || description.is_some()
            || icon.is_some()
            || banner.is_some()
            || traits.is_some()
            || games.is_some()
            || visibility.is_some();
        some.then_some(ServerSettingsChange::Profile {
            name,
            description,
            icon,
            banner,
            traits,
            games,
            visibility,
        })
    }
}
