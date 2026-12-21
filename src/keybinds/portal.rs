//! Keybinds on Wayland: the GlobalShortcuts portal, through `ashpd`. One
//! session binds a shortcut for each keybind, described by its action and
//! offering its keys as the preferred trigger in the shortcuts
//! specification's words (`CTRL+SHIFT+m`). The desktop matches the keys, may
//! ask to allow each shortcut or give it others, and runs it from Activated to
//! Deactivated; the page says what it gave each.

use std::{any::Any, collections::HashMap};

use anyhow::{Result, anyhow};
use ashpd::{
    AppID,
    desktop::{
        CreateSessionOptions,
        global_shortcuts::{BindShortcutsOptions, GlobalShortcuts, NewShortcut, Shortcut},
    },
};
use futures_util::{StreamExt, stream};
use icebreak_protocol::{
    keybinds::{Reach, Status, Watched},
    runtime::BackgroundRuntime,
};
use icebreak_text::i18n::tr;

use super::{Sink, matcher::Matcher, watcher::Report};

#[cfg(test)]
mod tests;

/// What the portal said, from its signals.
enum Said {
    Down(String),
    Up(String),
    Changed(Vec<Shortcut>),
    Closed,
}

/// Binds the keybinds through the portal and runs them as the desktop says,
/// until what it returns is dropped, which ends the session with the
/// connection.
pub(super) fn start(
    watched: &[Watched],
    runtime: &BackgroundRuntime,
    report: Report,
    sink: Sink,
) -> Option<Box<dyn Any>> {
    report(Status::default());
    let wanted = wanted(watched);
    let mut matcher = Matcher::new(watched);
    let ids: Vec<String> = watched.iter().map(|watched| watched.id.clone()).collect();
    let task = runtime.spawn(async move {
        let error = run(&wanted, &ids, &mut matcher, &sink, &report).await;
        matcher.release_all(&mut |action, down| sink.act(action, down));
        if let Err(error) = error {
            tracing::info!(
                error = format!("{error:#}"),
                "no global keybinds through the portal"
            );
            report(super::watcher::focused_only(tr(
                "Your desktop doesn't offer Icebreak global shortcuts",
            )));
        }
    });
    Some(Box::new(task))
}

/// A shortcut to bind for each keybind: its id, what settings call its
/// action, and the keys Icebreak would like for it.
fn wanted(watched: &[Watched]) -> Vec<NewShortcut> {
    watched
        .iter()
        .map(|watched| {
            NewShortcut::new(watched.id.as_str(), watched.action.label())
                .preferred_trigger(watched.keys.trigger().as_deref())
        })
        .collect()
}

async fn run(
    wanted: &[NewShortcut],
    ids: &[String],
    matcher: &mut Matcher,
    sink: &Sink,
    report: &Report,
) -> Result<()> {
    // Names Icebreak to the portal, which outside a sandbox can't tell the
    // app otherwise; older portals don't have it.
    if let Ok(app) = AppID::try_from(crate::APP_ID) {
        let _ = ashpd::register_host_app(app).await;
    }
    let portal = GlobalShortcuts::new().await?;
    let session = portal
        .create_session(CreateSessionOptions::default())
        .await?;
    // The signals are listened for before the shortcuts are bound, so none
    // that the binding starts is missed.
    let down = portal
        .receive_activated()
        .await?
        .map(|signal| Said::Down(signal.shortcut_id().to_owned()));
    let up = portal
        .receive_deactivated()
        .await?
        .map(|signal| Said::Up(signal.shortcut_id().to_owned()));
    let changed = portal
        .receive_shortcuts_changed()
        .await?
        .map(|signal| Said::Changed(signal.shortcuts().to_vec()));
    let closed = session.receive_closed().await?.map(|_| Said::Closed);
    let bound = portal
        .bind_shortcuts(&session, wanted, None, BindShortcutsOptions::default())
        .await?
        .response()?;
    report(Status {
        reach: Reach::Desktop,
        given: given(bound.shortcuts()),
    });

    let mut said = stream::select(stream::select(down, up), stream::select(changed, closed));
    while let Some(said) = said.next().await {
        match said {
            Said::Down(id) => set(matcher, ids, &id, true, sink),
            Said::Up(id) => set(matcher, ids, &id, false, sink),
            Said::Changed(shortcuts) => report(Status {
                reach: Reach::Desktop,
                given: given(&shortcuts),
            }),
            Said::Closed => return Err(anyhow!("the desktop closed the shortcuts' session")),
        }
    }
    Err(anyhow!("the session bus closed"))
}

/// The portal says a shortcut went down or came up, having matched its keys.
fn set(matcher: &mut Matcher, ids: &[String], id: &str, down: bool, sink: &Sink) {
    if let Some(binding) = ids.iter().position(|keybind| keybind == id) {
        matcher.set(binding, down, &mut |action, down| sink.act(action, down));
    }
}

/// Each shortcut's trigger, in the desktop's words; empty for one it bound
/// to no keys yet.
fn given(shortcuts: &[Shortcut]) -> HashMap<String, String> {
    shortcuts
        .iter()
        .map(|shortcut| {
            (
                shortcut.id().to_owned(),
                shortcut.trigger_description().to_owned(),
            )
        })
        .collect()
}
