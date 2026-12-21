//! Discord's own links, opened in Icebreak rather than the browser: a link
//! clicked in a message, and one a later start of Icebreak or the system
//! handed over (`discord:` links the desktop registered, `--open-link`),
//! which Rune brings to `hear_links`' hooks once `instance::claim_instance`
//! made this the folder's Icebreak.

use std::ffi::OsString;

use crate::discord::{self, DiscordRoute};
use icebreak_app_state::{Action, AppState, Navigation, OverlayAction, PlaceAction};
use icebreak_core::application::discord_account::traits::DiscordLinks;
use icebreak_text::links;
use rune::{App, LaunchArgs, Tx};

use crate::window::Window;

/// Hears what later starts and the system hand over: a link on one of
/// Icebreak's schemes (`on_open_url`), a start with its arguments
/// (`on_open_args`, which also takes the web links the schemes leave out
/// and keeps `--background` from raising a window), and the system asking
/// to reopen (`on_reopen`: D-Bus's `Activate`, the Dock). Files the system
/// opens aren't Icebreak's to open, so `on_open_files` is left unset.
pub fn hear_links(app: App<Window>) -> App<Window> {
    app.on_open_url(Window::link_opened)
        .on_open_args(Window::started_again)
        .on_reopen(Window::reopened)
}

/// A link Icebreak can open from outside: one of Discord's, written as one
/// word, or the link a Windows notification's click opens (`notify`), as it
/// came. None for any other.
pub fn link_to_open(link: &str) -> Option<String> {
    discord::discord_link(link)
        .or_else(|| crate::notify::room_of_link(link).map(|_| link.to_owned()))
}

/// The link among a later start's arguments, if any, written as one word:
/// the last one Icebreak can open, whatever scheme it is on.
fn link_among(args: &[OsString]) -> Option<String> {
    args.iter()
        .rev()
        .filter_map(|argument| argument.to_str())
        .find_map(link_to_open)
}

/// Whether a start was for the tray only.
fn for_the_tray(args: &[OsString]) -> bool {
    args.iter().any(|argument| argument == "--background")
}

impl Window {
    /// A link on one of Icebreak's schemes, from the system or a later start:
    /// opened once Discord is online, with the window brought forward. The
    /// first start's own link comes here too before the window runs, where
    /// `Options::open_link` has it already.
    fn link_opened(&mut self, link: &str, _: &mut Tx) {
        match link_to_open(link) {
            Some(link) => self.around.hand_over(Some(link), true),
            None => tracing::warn!("the system handed Icebreak a link it can't open"),
        }
    }

    /// A later start's arguments: its link, if it has one, and the window,
    /// unless it was started for the tray and nothing more.
    fn started_again(&mut self, launch: LaunchArgs, _: &mut Tx) {
        let link = link_among(launch.args());
        if link.is_none() && for_the_tray(launch.args()) {
            tracing::info!("Icebreak already runs; nothing to start in the tray");
            return;
        }
        self.around.hand_over(link, true);
    }

    /// Reopened from outside, which brings a window forward that shows;
    /// one closed into the tray opens again here.
    fn reopened(&mut self, _visible: bool, _: &mut Tx) -> bool {
        if self.around.shown {
            return false;
        }
        self.around.hand_over(None, true);
        true
    }
}

/// What one of Discord's own links does here; none for a link the core
/// can't open now, which goes to the browser instead.
pub fn discord_action(state: &AppState, link: &str) -> Option<Action> {
    let route = discord::discord_route(links::masked(link).unwrap_or(link))
        .filter(|route| state.opens_discord_route(route))?;
    Some(match route {
        DiscordRoute::Invite { code } => Action::Place(PlaceAction::OpenInviteLink(code)),
        DiscordRoute::DirectMessages => {
            Action::Overlay(OverlayAction::Navigate(Navigation::DirectMessages))
        }
        DiscordRoute::Server { guild } => Action::Overlay(OverlayAction::Navigate(
            Navigation::Server(discord::server_id(&guild)),
        )),
        DiscordRoute::Channel { guild, channel } => {
            Action::Open(discord::room_id(&guild, &channel))
        }
        DiscordRoute::Message {
            guild,
            channel,
            message,
        } => Action::JumpInRoom {
            room: discord::room_id(&guild, &channel),
            item: format!("d:{message}"),
        },
        DiscordRoute::User { user } => Action::ShowProfile { user, large: false },
        DiscordRoute::Authorize { query } => Action::Place(PlaceAction::OpenOAuthLink(query)),
        DiscordRoute::Gift { code } => Action::Place(PlaceAction::OpenGiftLink(code)),
        DiscordRoute::Event { guild, event } => {
            Action::Place(PlaceAction::OpenEventLink { guild, event })
        }
        // Plugins aren't in the Rune window yet.
        DiscordRoute::PluginSignIn { .. } => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn a_link_the_core_cannot_open_goes_to_the_browser() {
        let state = AppState::default();
        assert!(discord_action(&state, "https://example.com/").is_none());
    }

    #[test]
    fn a_notifications_link_is_one_to_open() {
        let toast = "icebreak://notification/icebreak-1?room=riley";
        assert_eq!(link_to_open(toast).as_deref(), Some(toast));
        assert_eq!(link_to_open("https://example.com/"), None);
        assert_eq!(
            link_among(&args(&["--background", toast])),
            Some(toast.into())
        );
    }

    #[test]
    fn a_later_starts_link_is_found_among_its_arguments() {
        let link = "https://discord.com/channels/1/2";
        assert_eq!(
            link_among(&args(&["--background", link])),
            Some(link.into())
        );
        assert_eq!(link_among(&args(&["--open-link", link])), Some(link.into()));
        assert_eq!(link_among(&args(&["--data-dir", "/data"])), None);
    }

    #[test]
    fn only_the_tray_flag_keeps_a_start_from_raising_the_window() {
        assert!(for_the_tray(&args(&["--background"])));
        assert!(!for_the_tray(&args(&["--renderer", "gpu"])));
    }
}
