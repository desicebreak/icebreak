//! State the window keeps between frames for `view/profile_editor`.

use crate::ui::name_style::StyleDraft;
use icebreak_core::application::ProfileText;
use rune::TextEdit;

/// A field the window types in, and what it last told the core, so a frame
/// with no typing sends nothing and a change the core made (Reset, the
/// profile arriving) shows.
#[derive(Default)]
pub struct Typed {
    pub edit: TextEdit,
    pub told: String,
}

impl Typed {
    /// What was typed since the last look, to tell the core; otherwise the
    /// core's text, when it changed it, replaces the field's.
    pub fn follow(&mut self, core: &str) -> Option<String> {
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

    pub fn clear(&mut self) {
        if !self.told.is_empty() || !self.edit.text.is_empty() {
            *self = Self::default();
        }
    }
}

/// Settings' two tabs, as Discord names them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Main,
    Servers,
}

/// What opens over the card: the server tags, its More menu, a theme
/// colour's code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pop {
    Tag,
    More,
}

/// What the editor keeps between frames.
pub struct EditorUi {
    pub name: Typed,
    pub pronouns: Typed,
    pub bio: Typed,
    pub colour: Typed,
    pub top: Typed,
    pub bottom: Typed,
    pub tag_query: TextEdit,
    /// The code of the colour the name style window is on.
    pub style_code: TextEdit,
    pub tab: Tab,
    /// The tab under the card: Board, Activity or Wishlist.
    pub tab_page: crate::view::profile_look::Tab,
    /// The board's widgets showing all their games.
    pub expanded: std::collections::HashSet<usize>,
    /// The server list's choices are open on the Servers tab.
    pub choosing: bool,
    /// Settings' Profiles was the page in view at the last look.
    pub here: bool,
    /// The styles column shows beside the card.
    pub side: bool,
    pub pop: Option<Pop>,
    /// The banner colour's box is open.
    pub colour_open: bool,
    /// The Display Name Style window, while it's open.
    pub style: Option<StyleDraft>,
    /// The editor whose pictures were asked for, and whether its profile had
    /// come.
    pub asked: (u64, bool),
}

impl Default for EditorUi {
    fn default() -> Self {
        Self {
            name: Typed::default(),
            pronouns: Typed::default(),
            bio: Typed::default(),
            colour: Typed::default(),
            top: Typed::default(),
            bottom: Typed::default(),
            tag_query: TextEdit::default(),
            style_code: TextEdit::default(),
            tab: Tab::Main,
            tab_page: crate::view::profile_look::Tab::Activity,
            expanded: std::collections::HashSet::new(),
            choosing: false,
            here: false,
            side: true,
            pop: None,
            colour_open: false,
            style: None,
            asked: (0, false),
        }
    }
}

impl EditorUi {
    pub fn field(&mut self, field: ProfileText) -> &mut Typed {
        match field {
            ProfileText::Name => &mut self.name,
            ProfileText::Pronouns => &mut self.pronouns,
            ProfileText::Bio => &mut self.bio,
            ProfileText::Colour => &mut self.colour,
            ProfileText::ThemeTop => &mut self.top,
            ProfileText::ThemeBottom => &mut self.bottom,
        }
    }

    /// What is open on the card ends.
    pub fn stop(&mut self) {
        self.pop = None;
        self.colour_open = false;
        self.choosing = false;
    }
}
