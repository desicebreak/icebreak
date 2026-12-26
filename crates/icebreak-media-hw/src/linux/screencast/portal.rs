//! The screen cast portal: the desktop's dialog picks a screen or window,
//! and the portal opens a PipeWire remote that has only its stream.

use std::os::fd::OwnedFd;
use std::time::{Duration, Instant};

use super::output::{Kind, Source};
use ashpd::desktop::{
    CreateSessionOptions, PersistMode, ResponseError, Session,
    screencast::{
        CursorMode, OpenPipeWireRemoteOptions, Screencast, SelectSourcesOptions, SourceType,
        StartCastOptions, Streams,
    },
};
use ashpd::{
    PortalError,
    zbus::{self, DBusError as _},
};

/// The screen or window picked: the PipeWire remote and node to capture,
/// and the size the portal said it has.
pub struct Picked {
    pub remote: OwnedFd,
    pub node: u32,
    pub size: Option<(u32, u32)>,
    /// What was picked, to tell which output it is.
    pub source: Source,
}

/// A screen cast session, which ends when dropped.
pub struct Portal {
    session: Session<Screencast>,
}

impl Portal {
    /// Asks the desktop's dialog for one screen or window, the cursor drawn
    /// into its pictures or left out.
    pub fn pick(cursor: bool) -> Result<(Self, Picked), Unpicked> {
        async_io::block_on(pick(cursor))
    }
}

/// Sooner than anyone sees a dialog and cancels it.
const UNSEEN: Duration = Duration::from_millis(400);

/// Why the portal gave nothing to share. What it said itself is logged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unpicked {
    /// The desktop has no screen cast portal, or none that starts.
    NoPortal,
    /// The portal cancelled by itself, with no dialog shown. The wlroots
    /// portal does without a chooser it can run, and when asked for windows
    /// with only slurp installed, which picks screens alone and which it
    /// then passes over.
    NoDialog,
    /// The person closed the dialog.
    Cancelled,
    /// Anything else went wrong in the portal.
    Failed,
}

impl Unpicked {
    /// What `error` means, `after` the dialog was asked for.
    fn of(error: &ashpd::Error, after: Duration) -> Self {
        let why = match error {
            ashpd::Error::Response(ResponseError::Cancelled) if after < UNSEEN => Self::NoDialog,
            ashpd::Error::Response(ResponseError::Cancelled) => Self::Cancelled,
            error if missing(error) => Self::NoPortal,
            _ => Self::Failed,
        };
        tracing::info!(
            %error,
            after_ms = after.as_millis() as u64,
            ?why,
            "the screen cast portal picked nothing"
        );
        why
    }
}

/// Has the dialog pick a screen, or a window too with `windows`.
async fn choose(
    portal: &Screencast,
    cursor: bool,
    windows: bool,
) -> Result<(Session<Screencast>, Streams), Unpicked> {
    let session = portal
        .create_session(CreateSessionOptions::default())
        .await
        .map_err(|error| failed(&error))?;
    let cursors = portal.available_cursor_modes().await.unwrap_or_default();
    let cursor_mode = if cursor && cursors.contains(CursorMode::Embedded) {
        CursorMode::Embedded
    } else {
        CursorMode::Hidden
    };
    let sources = if windows {
        SourceType::Monitor | SourceType::Window
    } else {
        SourceType::Monitor.into()
    };
    let options = SelectSourcesOptions::default()
        .set_cursor_mode(cursor_mode)
        .set_sources(sources)
        .set_multiple(false)
        .set_persist_mode(PersistMode::DoNot);
    // The portal itself may have had to start until here.
    let asked = Instant::now();
    let streams = async {
        portal.select_sources(&session, options).await?.response()?;
        portal
            .start(&session, None, StartCastOptions::default())
            .await?
            .response()
    };
    match streams.await {
        Ok(streams) => Ok((session, streams)),
        Err(error) => {
            let why = Unpicked::of(&error, asked.elapsed());
            let _ = session.close().await;
            Err(why)
        }
    }
}

/// The portal broke off outside its dialog.
fn failed(error: &ashpd::Error) -> Unpicked {
    tracing::warn!(%error, "the screen cast portal failed");
    if missing(error) {
        Unpicked::NoPortal
    } else {
        Unpicked::Failed
    }
}

/// Whether nothing on the bus is the screen cast portal: no portal at all,
/// or one with no backend that casts screens. The first call says so, as
/// ashpd makes its proxy either way.
fn missing(error: &ashpd::Error) -> bool {
    let error = match error {
        ashpd::Error::PortalNotFound(_) => return true,
        ashpd::Error::Zbus(error) | ashpd::Error::Portal(PortalError::ZBus(error)) => error,
        _ => return false,
    };
    match error {
        zbus::Error::InterfaceNotFound => true,
        zbus::Error::MethodError(name, ..) => gone(name.as_str()),
        zbus::Error::FDO(error) => gone(error.name().as_str()),
        _ => false,
    }
}

/// Whether D-Bus's error `name` says nothing answers there.
fn gone(name: &str) -> bool {
    name.strip_prefix("org.freedesktop.DBus.Error.")
        .is_some_and(|name| {
            matches!(
                name,
                "ServiceUnknown" | "NameHasNoOwner" | "UnknownInterface" | "UnknownMethod"
            )
        })
}

async fn pick(cursor: bool) -> Result<(Portal, Picked), Unpicked> {
    let portal = Screencast::new().await.map_err(|error| {
        tracing::warn!(%error, "no screen cast portal");
        Unpicked::NoPortal
    })?;
    let (session, streams) = match choose(&portal, cursor, true).await {
        Err(Unpicked::NoDialog) => {
            tracing::info!("no dialog for a screen or window; asking for a screen");
            choose(&portal, cursor, false).await?
        }
        picked => picked?,
    };
    let Some(stream) = streams.streams().first() else {
        tracing::warn!("the screen cast portal's dialog gave no stream");
        return Err(Unpicked::Failed);
    };
    let node = stream.pipe_wire_node_id();
    let size = stream.size().and_then(|(width, height)| {
        Some((u32::try_from(width).ok()?, u32::try_from(height).ok()?))
    });
    let source = Source {
        kind: stream.source_type().map(|source| match source {
            SourceType::Monitor => Kind::Monitor,
            _ => Kind::Other,
        }),
        name: stream.mapping_id().map(str::to_owned),
        position: stream.position(),
        size: stream.size(),
    };
    let remote = portal
        .open_pipe_wire_remote(&session, OpenPipeWireRemoteOptions::default())
        .await
        .map_err(|error| failed(&error))?;
    let picked = Picked {
        remote,
        node,
        size,
        source,
    };
    Ok((Portal { session }, picked))
}

impl Drop for Portal {
    fn drop(&mut self) {
        let _ = async_io::block_on(self.session.close());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_nobody_could_have_seen_is_not_a_person_cancelling() {
        let cancelled = ashpd::Error::Response(ResponseError::Cancelled);
        let soon = Duration::from_millis(38);
        assert_eq!(Unpicked::of(&cancelled, soon), Unpicked::NoDialog);
        let later = Duration::from_secs(2);
        assert_eq!(Unpicked::of(&cancelled, later), Unpicked::Cancelled);
        let other = ashpd::Error::Response(ResponseError::Other);
        assert_eq!(Unpicked::of(&other, soon), Unpicked::Failed);
    }
    #[test]
    fn a_portal_that_isnt_on_the_bus_is_told_from_one_that_failed() {
        let answer = |error| ashpd::Error::from(PortalError::ZBus(zbus::Error::from(error)));
        let words = || "The name was not provided by any .service files".to_owned();
        let unknown = answer(zbus::fdo::Error::ServiceUnknown(words()));
        assert_eq!(failed(&unknown), Unpicked::NoPortal);
        let no_backend = answer(zbus::fdo::Error::UnknownMethod(words()));
        assert_eq!(failed(&no_backend), Unpicked::NoPortal);
        assert_eq!(
            failed(&answer(zbus::fdo::Error::NoReply(words()))),
            Unpicked::Failed
        );
    }
}
