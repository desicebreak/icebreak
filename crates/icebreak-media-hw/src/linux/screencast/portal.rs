//! The screen cast portal: the desktop's dialog picks a screen or window,
//! and the portal opens a PipeWire remote that has only its stream.

use std::os::fd::OwnedFd;

use anyhow::{Context as _, Result, anyhow};

use super::output::{Kind, Source};
use ashpd::desktop::{
    CreateSessionOptions, PersistMode, Session,
    screencast::{
        CursorMode, OpenPipeWireRemoteOptions, Screencast, SelectSourcesOptions, SourceType,
        StartCastOptions,
    },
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
    pub fn pick(cursor: bool) -> Result<(Self, Picked)> {
        async_io::block_on(pick(cursor))
    }
}

async fn pick(cursor: bool) -> Result<(Portal, Picked)> {
    let portal = Screencast::new()
        .await
        .context("this desktop has no screen sharing dialog")?;
    let session = portal
        .create_session(CreateSessionOptions::default())
        .await?;
    let cursors = portal.available_cursor_modes().await.unwrap_or_default();
    let cursor_mode = if cursor && cursors.contains(CursorMode::Embedded) {
        CursorMode::Embedded
    } else {
        CursorMode::Hidden
    };
    portal
        .select_sources(
            &session,
            SelectSourcesOptions::default()
                .set_cursor_mode(cursor_mode)
                .set_sources(SourceType::Monitor | SourceType::Window)
                .set_multiple(false)
                .set_persist_mode(PersistMode::DoNot),
        )
        .await?
        .response()?;
    let streams = portal
        .start(&session, None, StartCastOptions::default())
        .await?
        .response()
        .context("Screen sharing was cancelled")?;
    let stream = streams
        .streams()
        .first()
        .ok_or_else(|| anyhow!("the dialog picked nothing to share"))?;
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
        .await?;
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
