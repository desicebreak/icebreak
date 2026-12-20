//! Opening Discord's links in Icebreak (Settings → Window): Rune claims the
//! `discord:` and `icebreak:` schemes for this app, on Linux in the person's
//! default applications, on Windows in their registry, and gives each
//! previous handler back when the switch goes off. What Rune says of the
//! previous handlers is kept in the data folder, as the switch is a
//! setting, not something Icebreak asks of the desktop each start. Without a
//! window the switch isn't offered; the uninstaller gives the links back with
//! no window through [`release`].

use std::{fmt::Write as _, path::Path};

use icebreak_core::runtime::BackgroundTask;
use rune::{AppHandle, UrlSchemeRestore, UrlSchemeRestoreToken};

use crate::window::Window;

/// What the switch claims: Discord's links, and Icebreak's own, which
/// another app may have been chosen for.
pub(super) const SCHEMES: [&str; 2] = ["discord", "icebreak"];

/// In the data folder: each claimed scheme, a space and what Rune keeps to
/// give its previous handler back.
pub(super) const KEPT: &str = "url-scheme-previous";

/// Whether Discord's links open here, as last read, and the work reading or
/// changing it, which stops with the window.
#[derive(Default)]
pub struct DiscordLinks {
    on: Option<bool>,
    work: Option<BackgroundTask<()>>,
}

impl DiscordLinks {
    pub fn on(&self) -> Option<bool> {
        self.on
    }
}

impl Window {
    /// Reads whether Discord's links open here, which the system answers on
    /// a thread of its own; Settings shows it once it has.
    pub(crate) fn read_discord_links(&mut self) {
        let Some(handle) = self.around.handle.clone() else {
            return;
        };
        self.around.discord_links.work = Some(self.client.runtime().spawn(async move {
            let on = current(&handle).await;
            handle.update(move |window, _| window.around.discord_links.on = on);
        }));
    }

    /// Claims Discord's links for this Icebreak, or gives them back.
    pub(crate) fn change_discord_links(&mut self, on: bool) {
        let Some(handle) = self.around.handle.clone() else {
            return;
        };
        let root = self.client.root().to_owned();
        self.around.discord_links.on = Some(on);
        self.around.discord_links.work = Some(self.client.runtime().spawn(async move {
            if on {
                claim(&handle, &root).await;
            } else {
                give_back(&handle, &root).await;
            }
            let on = current(&handle).await;
            handle.update(move |window, _| {
                window.around.discord_links.on = on;
                window.read_platform();
            });
        }));
    }
}

/// Whether this app is the default for `discord:`, none where it can't be.
async fn current(handle: &AppHandle<Window>) -> Option<bool> {
    let status = handle
        .url_scheme_status(SCHEMES[0])
        .await
        .inspect_err(|error| tracing::debug!(%error, "could not read Discord's link handler"))
        .ok()?;
    status
        .can_claim
        .then(|| status.handler.is_some_and(|handler| handler.is_current_app))
}

/// Claims each scheme that isn't already this app's, keeping what Rune says
/// of the one it takes it from; a scheme claimed before keeps its first.
async fn claim(handle: &AppHandle<Window>, root: &Path) {
    let mut kept = read_kept(root);
    for scheme in SCHEMES {
        let ours = handle
            .url_scheme_status(scheme)
            .await
            .is_ok_and(|status| status.handler.is_some_and(|handler| handler.is_current_app));
        if ours && kept.iter().any(|(kept, _)| kept == scheme) {
            continue;
        }
        match handle.claim_url_scheme(scheme).await {
            Ok(token) if !ours && !kept.iter().any(|(kept, _)| kept == scheme) => {
                kept.push((scheme.to_owned(), token));
            }
            Ok(_) => {}
            Err(error) => tracing::warn!(%error, scheme, "could not claim a link scheme"),
        }
    }
    if let Err(error) = write_kept(root, &kept) {
        tracing::warn!(%error, "could not keep the previous link handlers");
    }
}

/// Puts each previous handler back where this app still has the scheme. A
/// claim with nothing kept (one an older build made) is only taken off.
async fn give_back(handle: &AppHandle<Window>, root: &Path) {
    let kept = read_kept(root);
    for scheme in SCHEMES {
        let token = kept
            .iter()
            .find(|(kept, _)| kept == scheme)
            .map(|(_, token)| token);
        match handle.restore_url_scheme(scheme, token).await {
            Ok(UrlSchemeRestore::Restored | UrlSchemeRestore::NotCurrentDefault) => {}
            Err(error) => tracing::warn!(%error, scheme, "could not give a link scheme back"),
        }
    }
    if let Err(error) = std::fs::remove_file(root.join(KEPT))
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "could not forget the previous link handlers");
    }
}

pub(super) fn read_kept(root: &Path) -> Vec<(String, UrlSchemeRestoreToken)> {
    std::fs::read_to_string(root.join(KEPT)).map_or_else(|_| Vec::new(), |text| parse_kept(&text))
}

fn parse_kept(text: &str) -> Vec<(String, UrlSchemeRestoreToken)> {
    text.lines()
        .filter_map(|line| {
            let (scheme, token) = line.split_once(' ')?;
            Some((scheme.to_owned(), token.parse().ok()?))
        })
        .collect()
}

fn write_kept(root: &Path, kept: &[(String, UrlSchemeRestoreToken)]) -> std::io::Result<()> {
    if kept.is_empty() {
        return Ok(());
    }
    std::fs::write(root.join(KEPT), kept_text(kept))
}

fn kept_text(kept: &[(String, UrlSchemeRestoreToken)]) -> String {
    let mut text = String::new();
    for (scheme, token) in kept {
        let _ = writeln!(text, "{scheme} {token}");
    }
    text
}

impl super::Around {
    /// Whether Discord's links open here, as the system last said; none
    /// until it has, and where they can't.
    pub fn discord_links(&self) -> Option<bool> {
        self.discord_links.on()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_rune_keeps_of_the_previous_handlers_reads_back() {
        let token: UrlSchemeRestoreToken =
            "rune-url-scheme-restore:v1:linux:discord:file=6d696d65617070732e6c697374;none"
                .parse()
                .expect("a token Rune wrote");
        let text = kept_text(&[("discord".to_owned(), token.clone())]);
        assert_eq!(parse_kept(&text), [("discord".to_owned(), token)]);
        assert!(parse_kept("discord not-a-token\n\nnonsense").is_empty());
    }
}
