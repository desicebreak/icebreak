//! The plugins' colours and sizes laid over the person's theme.
//!
//! Rune's [`Look`] holds the 17 colours its views read; the core's theme has
//! 37, and the manifest names those. A plugin's colour for one of the 17 is
//! laid over the look (unless it would leave text hard to read,
//! `ui::unreadable`); a token Rune has no field for is accepted and unused.
//! The look the person chose, the stock, is kept apart so that taking a
//! plugin away, or showing a screen no plugin may restyle, brings it back.

#[cfg(feature = "plugins")]
use crate::plugins::fold::WindowPluginsFold;
#[cfg(feature = "plugins")]
use crate::plugins::tabs::WindowPluginsTabs;
use icebreak_core::{
    application::Action,
    plugins::ui::{self, UiOverrides},
};
use rune::Color;

pub use crate::ui::plugins::Worn;
use crate::{
    look::{Chat, Look},
    window::Window,
};

/// A colour as the ARGB a plugin's is checked in.
fn argb(colour: Color) -> u32 {
    ui::parse_colour(&colour.hex()).unwrap_or(0)
}

/// The look's colour a plugin names `token`.
fn field<'a>(look: &'a mut Look, token: &str) -> Option<&'a mut Color> {
    Some(match token {
        "rail" => &mut look.rail,
        "sidebar" => &mut look.sidebar,
        "chat" => &mut look.chat,
        "raised" => &mut look.raised,
        "field" => &mut look.field,
        "hover" => &mut look.hover,
        "active" => &mut look.active,
        "line" => &mut look.line,
        "text" => &mut look.text,
        "secondary" => &mut look.secondary,
        "muted" => &mut look.muted,
        "faint" => &mut look.faint,
        "accent" => &mut look.accent,
        "on-accent" => &mut look.on_accent,
        "danger" => &mut look.danger,
        "on-danger" => &mut look.on_danger,
        "avatar" => &mut look.avatar,
        _ => return None,
    })
}

/// The theme's colours by the names plugins use, as `0xaarrggbb`, for
/// `Action::ThemeColours`: the ones Rune draws with.
pub(crate) fn stock_colours(look: &Look) -> Vec<(String, u32)> {
    let mut copy = *look;
    ui::COLOURS
        .iter()
        .filter_map(|token| {
            field(&mut copy, token).map(|colour| ((*token).to_owned(), argb(*colour)))
        })
        .collect()
}

/// `stock` with the plugins' colours laid over it, leaving out any that would
/// make text hard to read on it, and those refused, with why, for the log.
pub(crate) fn dressed(
    stock: &Look,
    overrides: &UiOverrides,
) -> (Look, Vec<(&'static str, String)>) {
    let overlay: Vec<(&'static str, u32)> = overrides
        .colours
        .iter()
        .map(|&(token, colour, _)| (token, colour))
        .collect();
    let refused = ui::unreadable(
        |token| {
            let mut copy = *stock;
            field(&mut copy, token).map(|colour| argb(*colour))
        },
        &overlay,
    );
    let mut shown = *stock;
    for (token, value) in overlay {
        if refused.iter().any(|(gone, _)| *gone == token) {
            continue;
        }
        if let Some(colour) = field(&mut shown, token) {
            *colour = Color::srgba(value.rotate_left(8));
        }
    }
    (shown, refused)
}

pub(crate) trait WindowPluginsLookDress {
    /// Whether what shows is a screen no plugin may restyle: signing in and
    /// its security question, a plugin's question about a site, the question
    /// before leaving for a link, and Settings → Plugins itself, where a
    /// plugin is turned off. These show the theme as the person chose it.
    fn plugin_protected(&self) -> bool;
    /// Lays the plugins' colours over the look, or takes them off, and tells
    /// the core the person's own colours when they changed. True when the
    /// look changed.
    fn sync_look(&mut self) -> bool;
}

impl WindowPluginsLookDress for Window {
    fn plugin_protected(&self) -> bool {
        let state = self.client.state();
        !(state.preview || state.account.is_some())
            || !state.mfa.is_empty()
            || state.plugin_consent.is_some()
            || self.plugins_ui.confirm_open.is_some()
            || self.leaving.is_some()
            || (self.settings.open
                && self.settings.section == crate::view::settings::Section::Plugins)
    }

    fn sync_look(&mut self) -> bool {
        self.load_strip_pictures();
        self.sync_folds();
        let version = self.plugins_ui.look.version;
        let protected = self.plugin_protected();
        let current = self.look;
        // The text size is the window's (`sync_prefs`), and colours alone
        // tell a look somebody else put in (a theme chosen) from ours.
        let sized = |look: Look| Look {
            size: current.size,
            ..look
        };
        let (stock, known) = match &self.plugins_ui.look.worn {
            Some(worn) if sized(worn.shown) == current => (sized(worn.stock), Some(worn.clone())),
            _ => (current, None),
        };
        let wants = self
            .plugins_ui
            .look
            .overrides
            .as_deref()
            .is_some_and(|overrides| !overrides.colours.is_empty())
            && !protected;
        let heard = Look {
            size: Chat::default(),
            ..stock
        };
        if self.plugins_ui.look.told != Some(heard) {
            self.plugins_ui.look.told = Some(heard);
            self.client
                .dispatch(Action::ThemeColours(stock_colours(&stock)));
        }
        let shown = match (wants, known) {
            (false, _) => stock,
            (true, Some(worn)) if worn.version == version => sized(worn.shown),
            (true, _) => {
                let overrides = self.plugins_ui.look.overrides.clone().unwrap_or_default();
                let (shown, refused) = dressed(&stock, &overrides);
                for (token, why) in refused {
                    tracing::info!(%token, %why, "a plugin's colour was left out");
                }
                shown
            }
        };
        self.plugins_ui.look.worn = (shown != stock).then_some(Worn {
            stock,
            shown,
            version,
        });
        let changed = shown != self.look;
        self.look = shown;
        changed
    }
}
