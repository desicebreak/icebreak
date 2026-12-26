//! The files of the open room's messages: the pictures of those on screen,
//! fetched a few at a time, the one the viewer shows, and files saved.
//!
//! Everything comes from the instance's own media route, without the account's
//! token, and no larger than its bound.

use std::{io::Write as _, path::PathBuf, sync::Arc};

use icebreak_media::decoders::decode_picture;
use icebreak_model::{
    chat::{
        MAX_PREVIEW_DOWNLOAD_BYTES, MAX_VIEW_DOWNLOAD_BYTES, PREVIEW_HEIGHT, PREVIEW_WIDTH,
        Picture, VIEW_HEIGHT, VIEW_WIDTH,
    },
    density::pixels,
    retry::{Passing, Tries},
};
use icebreak_protocol::chat::{Event, MediaCommand, MediaEvent};
use tokio::sync::{Semaphore, mpsc::UnboundedSender};
use url::Url;

use super::Login;
use crate::{
    media::{Bounds, Meter, Transform, attachment_url},
    model::Attachment,
};

/// How many pictures download at once.
const AT_ONCE: usize = 4;

/// A picture that was asked for: the room, the file's id, and what decoded.
pub(super) type Fetched = (String, String, Option<Arc<Picture>>);

/// Where the downloads report, and how many run at once.
pub(super) struct Downloads {
    pub sender: UnboundedSender<Fetched>,
    slots: Arc<Semaphore>,
}

impl Downloads {
    pub(super) fn new(sender: UnboundedSender<Fetched>) -> Self {
        Self {
            sender,
            slots: Arc::new(Semaphore::new(AT_ONCE)),
        }
    }
}

/// Whether a file is shown as a picture.
pub(super) fn is_picture(file: &Attachment) -> bool {
    file.content_type
        .as_deref()
        .is_some_and(|kind| kind.starts_with("image/") && kind != "image/svg+xml")
}

#[derive(Debug, PartialEq, Eq)]
enum Failed {
    TooLarge,
    Download,
}

/// Streams `url`'s bytes to `write`, giving up once they pass `max`. While
/// the instance is out of reach it's tried until they come.
async fn download(
    client: &reqwest::Client,
    url: Url,
    max: u64,
    mut write: impl FnMut(&[u8]) -> std::io::Result<()>,
) -> Result<(), Failed> {
    let mut tries = Tries::while_wanted();
    let mut written = 0;
    loop {
        let had = written;
        match download_once(client, url.clone(), max, &mut written, &mut write).await {
            Ok(()) => return Ok(()),
            Err(Stopped::Passing(failure)) => {
                if written > had {
                    tries.progressed();
                }
                let wait = tries.after(failure).ok_or(Failed::Download)?;
                tokio::time::sleep(wait).await;
            }
            Err(Stopped::ForGood(failed)) => return Err(failed),
        }
    }
}

/// Why one try at a download ended.
enum Stopped {
    Passing(Passing),
    ForGood(Failed),
}

/// One try at [`download`]: the first `written` bytes, which earlier tries
/// gave to `write`, are passed over.
async fn download_once(
    client: &reqwest::Client,
    url: Url,
    max: u64,
    written: &mut usize,
    write: &mut impl FnMut(&[u8]) -> std::io::Result<()>,
) -> Result<(), Stopped> {
    let unreachable = |_| Stopped::Passing(Passing::Unreachable);
    let mut response = client.get(url).send().await.map_err(unreachable)?;
    if !response.status().is_success() {
        return Err(Passing::of_status(response.status().as_u16())
            .map_or(Stopped::ForGood(Failed::Download), Stopped::Passing));
    }
    if response.content_length().is_some_and(|length| length > max) {
        return Err(Stopped::ForGood(Failed::TooLarge));
    }
    let bounds = Bounds {
        max_bytes: max,
        ..Bounds::default()
    };
    let mut meter = Meter::default();
    let mut at = 0;
    while let Some(chunk) = response.chunk().await.map_err(unreachable)? {
        meter
            .take(chunk.len(), &bounds)
            .map_err(|_| Stopped::ForGood(Failed::TooLarge))?;
        let new = &chunk[(*written - at).min(chunk.len())..];
        write(new).map_err(|_| Stopped::ForGood(Failed::Download))?;
        at += chunk.len();
        *written = at.max(*written);
    }
    Ok(())
}

/// A picture no larger than `width` by `height`, decoded off the session.
async fn picture(
    client: &reqwest::Client,
    url: Url,
    (width, height): (u32, u32),
    max: usize,
) -> Result<Option<Arc<Picture>>, Failed> {
    let mut data = Vec::new();
    download(client, url, max as u64, |chunk| {
        data.extend_from_slice(chunk);
        Ok(())
    })
    .await?;
    Ok(
        tokio::task::spawn_blocking(move || decode_picture(&data, width, height))
            .await
            .ok()
            .flatten()
            .map(Arc::new),
    )
}

impl Login {
    /// The address of `file` of the channel, sized to fit `size`.
    fn address(&self, channel: &str, file: &Attachment, size: Option<(u32, u32)>) -> Option<Url> {
        let transform = size.map_or_else(Transform::default, |(width, height)| Transform {
            width: Some(width),
            height: Some(height),
            ..Transform::default()
        });
        attachment_url(
            &self.account.discovered().endpoints,
            channel,
            file.id.as_str(),
            &file.filename,
            transform,
        )
        .ok()
    }

    /// Asks for the pictures of the messages on screen not asked for yet, and
    /// lets go of the others'.
    pub(super) fn load_pictures(&mut self, room: &str, downloads: &Downloads) {
        let Some(channel) = self.channel(room) else {
            return;
        };
        let wanted: Vec<Attachment> = self
            .visible
            .iter()
            .filter_map(|item| self.files.get(item))
            .flatten()
            .filter(|file| is_picture(file) && file.size <= MAX_PREVIEW_DOWNLOAD_BYTES as u64)
            .cloned()
            .collect();
        self.pictures
            .retain(|id, _| wanted.iter().any(|file| file.id.as_str() == id));
        for file in wanted {
            let id = file.id.as_str().to_owned();
            if self.pictures.contains_key(&id) {
                continue;
            }
            // A moving picture keeps to its points: each of its frames is
            // decoded as it plays.
            let size = if file.content_type.as_deref() == Some("image/gif") {
                (PREVIEW_WIDTH, PREVIEW_HEIGHT)
            } else {
                (pixels(PREVIEW_WIDTH), pixels(PREVIEW_HEIGHT))
            };
            let Some(url) = self.address(channel.as_str(), &file, Some(size)) else {
                continue;
            };
            // Held as asked for until it comes.
            self.pictures.insert(id.clone(), None);
            let (client, sender, slots) = (
                self.http.client().clone(),
                downloads.sender.clone(),
                downloads.slots.clone(),
            );
            let room = room.to_owned();
            tokio::spawn(async move {
                let Ok(_slot) = slots.acquire().await else {
                    return;
                };
                let found = picture(&client, url, size, MAX_PREVIEW_DOWNLOAD_BYTES)
                    .await
                    .ok()
                    .flatten();
                let _ = sender.send((room, id, found));
            });
        }
    }

    /// Carries out what the window asks of a file of the open room.
    pub(super) fn media(&self, command: MediaCommand, events: &UnboundedSender<Event>) {
        match command {
            MediaCommand::ViewImage {
                request,
                room,
                item,
                index,
            } => {
                let size = (VIEW_WIDTH, VIEW_HEIGHT);
                let url = self.file(&room, &item, index).and_then(|(channel, file)| {
                    is_picture(&file)
                        .then(|| self.address(&channel, &file, Some(size)))
                        .flatten()
                });
                let (client, events) = (self.http.client().clone(), events.clone());
                tokio::spawn(async move {
                    let picture = match url {
                        None => Err("This image is no longer available."),
                        Some(url) => {
                            match picture(&client, url, size, MAX_VIEW_DOWNLOAD_BYTES).await {
                                Ok(Some(picture)) => Ok(picture),
                                Ok(None) => Err(
                                    "Icebreak can't show this image. Save it to open it elsewhere.",
                                ),
                                Err(Failed::TooLarge) => Err(
                                    "This image is too large to show here. Save it to open it elsewhere.",
                                ),
                                Err(Failed::Download) => Err(
                                    "Icebreak couldn't download this image. Check your connection and try again.",
                                ),
                            }
                        }
                    };
                    let _ = events.send(Event::Media(MediaEvent::Image {
                        request,
                        room,
                        item,
                        index,
                        picture,
                    }));
                });
            }
            MediaCommand::SaveAttachment {
                room,
                item,
                index,
                path,
            } => {
                let url = self
                    .file(&room, &item, index)
                    .and_then(|(channel, file)| self.address(&channel, &file, None));
                let (client, events) = (self.http.client().clone(), events.clone());
                tokio::spawn(async move {
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let result = match url {
                        None => Err("This file is no longer available."),
                        Some(url) => save(&client, url, path).await,
                    };
                    let _ = events.send(Event::Media(MediaEvent::Saved { room, name, result }));
                });
            }
            _ => {}
        }
    }

    /// The file at `index` of the open room's message `item`, with its
    /// channel.
    fn file(&self, room: &str, item: &str, index: usize) -> Option<(String, Attachment)> {
        if self.opened.as_deref() != Some(room) {
            return None;
        }
        let file = self.files.get(item)?.get(index)?.clone();
        Some((self.channel(room)?.as_str().to_owned(), file))
    }
}

/// The largest file Icebreak saves.
const MAX_SAVE_BYTES: u64 = 4 << 30;

/// Downloads to a file beside `path`, then moves it there, so nothing half
/// written is left.
async fn save(client: &reqwest::Client, url: Url, path: PathBuf) -> Result<(), &'static str> {
    const WRITE: &str = "Icebreak could not write the file there. Choose another folder.";
    let folder = path.parent().unwrap_or(std::path::Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|_| WRITE)?;
    download(client, url, MAX_SAVE_BYTES, |chunk| file.write_all(chunk))
        .await
        .map_err(|failed| match failed {
            Failed::TooLarge => "This file is larger than Icebreak saves.",
            Failed::Download => {
                "Icebreak could not download this file. Check your connection and retry."
            }
        })?;
    file.persist(&path).map_err(|_| WRITE)?;
    Ok(())
}
