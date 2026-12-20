//! Discord RPC over local IPC, for games and tools using discord-rpc/arRPC.
//! Protocol: https://docs.discord.food/topics/rpc#ipc-transport.
//! Only local Rich Presence is exposed; account/voice control needs OAuth2
//! and is deliberately unsupported here.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};

use futures_util::future::BoxFuture;

use serde_json::{Value, json};

use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::{mpsc, watch},
    task::JoinSet,
};

use crate::{
    api::Api,
    service::{Snapshot, Status},
};

#[cfg(target_os = "linux")]
#[path = "linux.rs"]
mod transport;

#[cfg(windows)]
#[path = "windows.rs"]
mod transport;

use transport::{Socket, Stream, runtime_directory};

mod assets;

use assets::*;

const MAX_PACKET: usize = 64 * 1024;

/// The most image addresses a client's images are kept for: a music player
/// shows a new cover with each song.
const KEPT_IMAGES: usize = 32;

const MAX_CLIENTS: usize = 16;

const WAIT: Duration = Duration::from_secs(15);

enum Update {
    Activity(Option<Arc<Value>>),
    Images(Arc<Value>),
}

pub(crate) fn start(
    api: Arc<Api>,
    snapshots: watch::Receiver<Arc<Snapshot>>,
) -> watch::Receiver<Option<Arc<Value>>> {
    let (activity, receiver) = watch::channel(None);
    tokio::spawn(async move {
        // Tests must opt in to avoid advertising their fixture account on
        // the desktop. An explicit directory also helps Wine/sandbox bridges.
        let directory = std::env::var_os("ICEBREAK_DISCORD_RPC_DIR").map(PathBuf::from);
        let disabled = std::env::var_os("ICEBREAK_DISCORD_RPC").is_some_and(|v| v == "0")
            || (icebreak_discord_proto::client::test_server().is_some() && directory.is_none());
        if !disabled {
            let directory = directory.unwrap_or_else(runtime_directory);
            match Socket::bind(&directory).await {
                Ok(socket) => {
                    tracing::info!(path = %socket.path.display(), "Discord RPC listening");
                    serve(socket, api, snapshots, &activity).await;
                    activity.send_replace(None);
                    return;
                }
                Err(error) => tracing::warn!(
                    directory = %directory.display(),
                    error = %format_args!("{error:#}"),
                    "Discord RPC could not bind"
                ),
            }
        }
        // Keep the sender alive without work until the service drops its
        // receiver. No retry timer or extra thread when RPC is disabled.
        activity.closed().await;
    });
    receiver
}

async fn serve(
    mut socket: Socket,
    api: Arc<Api>,
    snapshots: watch::Receiver<Arc<Snapshot>>,
    activity: &watch::Sender<Option<Arc<Value>>>,
) {
    let (updates, mut incoming) = mpsc::channel(MAX_CLIENTS);
    let mut clients = JoinSet::new();
    let mut connected = HashSet::new();
    let mut next = 0_u64;
    let mut active = Vec::<(u64, Arc<Value>)>::new();
    loop {
        let removed = tokio::select! {
            biased;
            () = activity.closed() => break,
            Some(done) = clients.join_next(), if !clients.is_empty() => done.ok(),
            accepted = socket.accept(), if clients.len() < MAX_CLIENTS => {
                let Ok(stream) = accepted else {
                    // Out of descriptors, say: wait rather than end RPC for good.
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                };
                next += 1;
                let id = next;
                connected.insert(id);
                let api = api.clone();
                let snapshots = snapshots.clone();
                let updates = updates.clone();
                clients.spawn(async move {
                    if let Err(error) = connection(stream, api, snapshots, updates, id).await {
                        tracing::debug!(%error, "Discord RPC client ended");
                    }
                    id
                });
                continue;
            }
            Some((id, update)) = incoming.recv() => {
                // A client may finish between polling this queue and polling
                // JoinSet. Its queued final update must not resurrect a game.
                if !connected.contains(&id) {
                    continue;
                }
                match update {
                    Update::Activity(value) => {
                        active.retain(|(other, _)| *other != id);
                        if let Some(value) = value {
                            active.push((id, value));
                        }
                    }
                    Update::Images(value) => {
                        if let Some((_, previous)) = active.iter_mut().find(|(other, _)| *other == id) {
                            *previous = value;
                        }
                    }
                }
                None
            }
        };
        if let Some(id) = removed {
            connected.remove(&id);
            active.retain(|(other, _)| *other != id);
        }
        activity.send_if_modified(|shown| {
            let next = active.last().map(|(_, value)| value);
            if shown.as_ref() == next {
                false
            } else {
                *shown = next.cloned();
                true
            }
        });
    }
    // Dropping JoinSet aborts clients; Socket releases the listener.
}

/// Keeps partial framing across select! cancellations while an HTTP lookup
/// finishes. No extra reader task or polling timer per connected app.
#[derive(Default)]
struct Packets {
    header: [u8; 8],
    header_read: usize,
    payload: Vec<u8>,
    payload_read: usize,
}

impl Packets {
    async fn read(&mut self, stream: &mut (impl AsyncRead + Unpin)) -> Result<(u32, Vec<u8>)> {
        while self.header_read < self.header.len() {
            let read = stream.read(&mut self.header[self.header_read..]).await?;
            ensure!(read > 0, "RPC client disconnected");
            self.header_read += read;
        }
        let opcode = u32::from_le_bytes(self.header[..4].try_into()?);
        let size = u32::from_le_bytes(self.header[4..].try_into()?) as usize;
        ensure!(size <= MAX_PACKET, "RPC packet too large");
        self.payload.resize(size, 0);
        while self.payload_read < size {
            let read = stream.read(&mut self.payload[self.payload_read..]).await?;
            ensure!(read > 0, "RPC client disconnected");
            self.payload_read += read;
        }
        self.header_read = 0;
        self.payload_read = 0;
        Ok((opcode, std::mem::take(&mut self.payload)))
    }
}

#[cfg(test)]
async fn read(stream: &mut (impl AsyncRead + Unpin)) -> Result<(u32, Vec<u8>)> {
    Packets::default().read(stream).await
}

async fn write(stream: &mut (impl AsyncWrite + Unpin), opcode: u32, payload: &[u8]) -> Result<()> {
    let mut frame = Vec::with_capacity(8 + payload.len());
    frame.extend_from_slice(&opcode.to_le_bytes());
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(payload);
    tokio::time::timeout(WAIT, stream.write_all(&frame)).await??;
    Ok(())
}

async fn send(stream: &mut (impl AsyncWrite + Unpin), value: Value) -> Result<()> {
    // Some Windows clients parse each pipe read as a complete frame.
    let mut frame = vec![0; 8];
    serde_json::to_writer(&mut frame, &value)?;
    let payload_len = (frame.len() - 8) as u32;
    frame[..4].copy_from_slice(&1u32.to_le_bytes());
    frame[4..8].copy_from_slice(&payload_len.to_le_bytes());
    tokio::time::timeout(WAIT, stream.write_all(&frame)).await??;
    Ok(())
}

async fn connection(
    mut stream: Stream,
    api: Arc<Api>,
    snapshots: watch::Receiver<Arc<Snapshot>>,
    updates: mpsc::Sender<(u64, Update)>,
    id: u64,
) -> Result<()> {
    let mut packets = Packets::default();
    let (opcode, payload) = tokio::time::timeout(WAIT, packets.read(&mut stream)).await??;
    let handshake: Value = serde_json::from_slice(&payload)?;
    let client = handshake["client_id"].as_str().unwrap_or_default();
    let version = &handshake["v"];
    if opcode != 0 || (version != 1 && version != "1") || !snowflake(client) {
        write(
            &mut stream,
            2,
            br#"{"code":4000,"message":"Invalid RPC handshake"}"#,
        )
        .await?;
        return Ok(());
    }
    let client = client.to_owned();
    // A connected, idle game must not retain its handshake JSON/packet buffer.
    drop(handshake);
    drop(payload);
    // A game that retries while Discord is offline must not cost an API call each time.
    ensure!(
        snapshots.borrow().status == Status::Online,
        "Discord is not connected"
    );
    let application = tokio::time::timeout(WAIT, api.rpc_application(&client)).await??;
    let name = application["name"]
        .as_str()
        .context("RPC application has no name")?
        .to_owned();
    drop(application);
    let user = {
        let snapshot = snapshots.borrow();
        ensure!(
            snapshot.status == Status::Online,
            "Discord is not connected"
        );
        json!({"id": snapshot.user_id, "username": snapshot.account.as_ref().map(|a| a.name.as_str()),
            "discriminator": "0", "avatar": null, "bot": false})
    };
    send(&mut stream, json!({"cmd":"DISPATCH", "evt":"READY", "nonce":null,
        "data":{"v":1,"config":{"cdn_host":"cdn.discordapp.com","api_endpoint":"//discord.com/api","environment":"production"},"user":user}})).await?;
    let mut assets = None;
    let mut images = Assets::new();
    let (mut input, mut output) = tokio::io::split(stream);
    let mut loading: Option<BoxFuture<'_, LoadedImages>> = None;
    loop {
        let (opcode, payload) = tokio::select! {
            received = packets.read(&mut input) => received?,
            Some(LoadedImages { base, pictures, named, external }) = async {
                Some(loading.as_mut()?.as_mut().await)
            }, if loading.is_some() => {
                loading = None;
                if let Some(named) = named {
                    assets = Some(named);
                }
                if let Some(external) = external {
                    remember_images(&mut images, external, &pictures);
                }
                let resolved = normalize_images(&pictures, assets.as_ref(), &images)?;
                if let Some(resolved) = resolved.filter(|resolved| base.get("assets") != Some(resolved)) {
                    let mut value = Arc::unwrap_or_clone(base);
                    value["assets"] = resolved;
                    updates.send((id, Update::Images(Arc::new(value)))).await?;
                }
                continue;
            }
        };
        match opcode {
            2 => return Ok(()),
            3 => {
                write(&mut output, 4, &payload).await?;
                continue;
            }
            4 => continue,
            1 => {}
            _ => bail!("invalid RPC opcode"),
        }
        let mut packet: Value = serde_json::from_slice(&payload)?;
        drop(payload);
        let cmd = packet["cmd"].as_str().unwrap_or_default();
        let nonce = &packet["nonce"];
        if cmd != "SET_ACTIVITY" {
            send(
                &mut output,
                json!({"cmd":cmd,"nonce":nonce,"evt":"ERROR",
                "data":{"code":4002,"message":"Only SET_ACTIVITY is supported"}}),
            )
            .await?;
            continue;
        }
        let result = (|| {
            let args = &packet["args"];
            ensure!(
                args["pid"].as_u64().is_some_and(|pid| pid > 0),
                "pid must be a positive integer"
            );
            let activity = args
                .get("activity")
                .context("activity is required (null clears it)")?;
            if activity.is_null() {
                return Ok(None);
            }
            normalize(activity, &client, &name, assets.as_ref(), &images)
                .map(|value| Some(Arc::new(value)))
        })();
        match result {
            Ok(value) => {
                // Dropping the old future cancels its HTTP work and discards any late result.
                loading = None;
                updates.send((id, Update::Activity(value.clone()))).await?;
                send(
                    &mut output,
                    json!({"cmd":cmd,"nonce":nonce,"evt":null,"data":value}),
                )
                .await?;
                if let Some(base) = value {
                    let pictures = packet["args"]["activity"]["assets"].take();
                    let (named, addresses) = missing_images(&pictures, assets.as_ref(), &images);
                    if named || !addresses.is_empty() {
                        loading = Some(Box::pin(load_images(
                            &api, &client, base, pictures, named, addresses,
                        )));
                    }
                }
            }
            Err(error) => {
                send(
                    &mut output,
                    json!({"cmd":cmd,"nonce":nonce,"evt":"ERROR",
                    "data":{"code":4000,"message":error.to_string()}}),
                )
                .await?;
            }
        }
    }
}

fn missing_images(
    pictures: &Value,
    assets: Option<&Assets>,
    images: &Assets,
) -> (bool, Vec<String>) {
    let mut named = false;
    let mut addresses = Vec::new();
    for image in ["large_image", "small_image"]
        .iter()
        .filter_map(|key| pictures[key].as_str())
        .filter(|image| !image.is_empty())
    {
        if web_address(image, usize::MAX) {
            if image.len() <= 512
                && !images.contains_key(image)
                && !addresses.iter().any(|url| url == image)
            {
                addresses.push(image.to_owned());
            }
        } else {
            named |= assets.is_none() && !snowflake(image);
        }
    }
    (named, addresses)
}

struct LoadedImages {
    base: Arc<Value>,
    pictures: Value,
    named: Option<Assets>,
    external: Option<Assets>,
}

#[cfg(test)]
mod tests;
