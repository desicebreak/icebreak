use super::*;

impl OpenChannel {
    /// Queue encoded media just outside the rendered window. Only newly
    /// adjacent rows contribute work as the viewport moves.
    pub(in super::super) fn nearby_media(&mut self, items: &[String], count: usize) -> Vec<String> {
        use std::ops::Bound::{Excluded, Unbounded};
        let messages = &self.shown.messages;
        let mut bounds: Option<(u64, u64)> = None;
        for order in items
            .iter()
            .filter_map(|item| discord::item_order(item))
            .filter(|order| messages.contains_key(order))
        {
            bounds = Some(match bounds {
                Some((min, max)) => (min.min(order), max.max(order)),
                None => (order, order),
            });
        }
        let Some((first, last)) = bounds else {
            return vec![];
        };
        let before = messages.range(..first).rev().take(count);
        let after = messages.range((Excluded(last), Unbounded)).take(count);
        let mut next = HashSet::with_capacity(count * 2);
        let mut urls = Vec::new();
        for (&order, message) in before.chain(after) {
            let Some(row) = self.rendered.get(&order) else {
                continue;
            };
            if row.blocked || row.ignored || !next.insert(order) || self.warmed.contains(&order) {
                continue;
            }
            urls.extend(row.avatar.iter().filter(|url| !url.is_empty()).cloned());
            urls.extend(
                row.emoji
                    .iter()
                    .filter(|emoji| !emoji.picture.is_empty())
                    .map(|emoji| emoji.picture.clone()),
            );
            urls.extend(
                message
                    .attachments
                    .iter()
                    .filter(|file| !file.spoiler && !file.audio)
                    .filter_map(|file| file.preview_url.clone()),
            );
        }
        self.warmed = next;
        urls
    }

    /// The avatars, emoji and pictures of its newest `count` messages, to
    /// have on disk before it opens.
    pub(super) fn media_of<'a>(
        &self,
        names: &Names,
        messages: impl Iterator<Item = &'a Message>,
    ) -> Vec<String> {
        let guild = Some(self.guild.as_str());
        let mut seen = HashSet::new();
        let mut urls = Vec::new();
        for message in messages {
            let avatar = message_author_with(names, guild, message).1;
            let previews = message
                .attachments
                .iter()
                .filter(|file| !file.spoiler && !file.audio)
                .filter_map(|file| file.preview_url.clone());
            for url in std::iter::once(avatar).chain(previews) {
                if !url.is_empty() && seen.insert(url.clone()) {
                    urls.push(url);
                }
            }
        }
        urls
    }

    pub fn picture(&mut self, url: String, picture: Option<Arc<Picture>>) {
        let _ = self.apply_picture(url, picture);
    }

    /// Applies a finished preview download, returning whether any rendered or
    /// visible message used `url` and therefore needs republishing.
    pub(in super::super) fn apply_picture(
        &mut self,
        url: String,
        picture: Option<Arc<Picture>>,
    ) -> bool {
        // One that finished after the channel closed and gave it up.
        if !self.requested.contains(&url) {
            return false;
        }
        if let Some(picture) = &picture {
            self.previews
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(url.clone(), picture.clone());
        }
        let mut affected = false;
        for (order, message) in &self.shown.messages {
            if message.attachments.iter().any(|attachment| {
                attachment.preview_url.as_ref() == Some(&url)
                    || attachment.still_url.as_ref() == Some(&url)
            }) && (self.rendered.remove(order).is_some() || self.visible.contains(order))
            {
                affected = true;
            }
        }
        self.pictures.insert(url, picture);
        affected
    }

    /// Drops the previous view's decoded handles and asks only for media in
    /// the new view. Cached previews can return without reading their files.
    pub(in super::super) fn visible(&mut self, items: Vec<String>) -> bool {
        self.visible_slice(&items)
    }

    /// Like [`Self::visible`], without consuming `items` so adjacent media
    /// warming can reuse the same slice right after publishing.
    pub(in super::super) fn visible_slice(&mut self, items: &[String]) -> bool {
        let visible: HashSet<_> = items
            .iter()
            .filter_map(|item| discord::item_order(item))
            .collect();
        if self.visible == visible {
            return false;
        }
        // Only rows with a preview that entered or left the viewport need to
        // render again to take theirs or let it go.
        let shown = &self.shown.messages;
        for order in self.visible.symmetric_difference(&visible) {
            if shown.get(order).is_some_and(|message| {
                message.attachments.iter().any(|attachment| {
                    attachment.preview_url.is_some() || attachment.still_url.is_some()
                })
            }) {
                self.rendered.remove(order);
            }
        }
        self.visible = visible;
        let urls: HashSet<_> = self
            .visible
            .iter()
            .filter_map(|order| shown.get(order))
            .flat_map(|message| &message.attachments)
            .flat_map(|attachment| attachment.preview_url.iter().chain(&attachment.still_url))
            .collect();
        self.pictures.retain(|url, _| urls.contains(url));
        self.requested.retain(|url| urls.contains(url));
        true
    }

    /// The originals to ask Discord for, of the replies on screen Discord
    /// said nothing about. One already loaded, or deleted while the channel
    /// was open, needs no asking.
    pub(in super::super) fn originals_wanted(&mut self) -> Vec<String> {
        let wanted: HashSet<String> = self
            .visible
            .iter()
            .filter_map(|order| match &self.shown.messages.get(order)?.reply {
                Some(DiscordReply::Unknown { id })
                    if !id.is_empty() && !self.originals.contains_key(id) =>
                {
                    Some(id.clone())
                }
                _ => None,
            })
            .collect();
        wanted
            .into_iter()
            .filter(|id| {
                let order = id.parse().unwrap_or_default();
                let known = if self.deleted.contains(&order) {
                    Some(DiscordReply::Deleted)
                } else {
                    self.message(order).map(DiscordReply::quoting)
                };
                self.originals.insert(id.clone(), false);
                match known {
                    Some(known) => {
                        self.original(id, Ok(Some(known)));
                        false
                    }
                    None => true,
                }
            })
            .collect()
    }

    /// Asks Discord for the originals of the replies on screen, one after
    /// another.
    pub(super) fn load_originals(&mut self, discord: &Discord, done: &UnboundedSender<Done>) {
        // Offline, they wait for the publish that comes with Discord back.
        if discord.snapshots().borrow().status != Status::Online {
            return;
        }
        let wanted = self.originals_wanted();
        if wanted.is_empty() {
            return;
        }
        let (discord, done) = (discord.clone(), done.clone());
        let (room, guild, channel) = (self.room.clone(), self.guild.clone(), self.channel.clone());
        self.tasks.spawn(async move {
            for id in wanted {
                let result = discord
                    .original(&guild, &channel, &id)
                    .await
                    .map_err(|error| error.to_string());
                let _ = done.send(Done::Original {
                    room: room.clone(),
                    id,
                    result,
                });
            }
        });
    }

    /// What came of looking up an original: the replies quoting it show it,
    /// or that it's gone. Without an answer, they say it couldn't be loaded.
    pub(in super::super) fn original(
        &mut self,
        id: &str,
        result: Result<Option<DiscordReply>, String>,
    ) {
        let quote = match result {
            Ok(original) => {
                self.originals.remove(id);
                Some(original.unwrap_or(DiscordReply::Deleted))
            }
            Err(error) => {
                tracing::debug!(%error, "a reply's original didn't load");
                self.originals.insert(id.to_owned(), true);
                None
            }
        };
        let quotes = |message: &Message| matches!(&message.reply, Some(DiscordReply::Unknown { id: original }) if original == id);
        for run in std::iter::once(&mut self.shown).chain(self.latest.as_mut()) {
            for (order, message) in run
                .messages
                .iter_mut()
                .filter(|(_, message)| quotes(message))
            {
                self.rendered.remove(order);
                if let Some(quote) = &quote {
                    message.reply = Some(quote.clone());
                }
            }
        }
    }

    /// A sent message's attachment at `index`.
    pub(in super::super) fn attachment(
        &self,
        item: &str,
        index: usize,
    ) -> Option<&icebreak_discord_proto::message::Attachment> {
        sent_id(item)
            .and_then(|id| self.message(id.parse().unwrap_or_default()))
            .and_then(|message| message.attachments.get(index))
    }

    pub fn save(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        item: &str,
        index: usize,
        path: PathBuf,
    ) {
        let attachment = self.attachment(item, index);
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let room = self.room.clone();
        let Some(url) = attachment.map(|attachment| attachment.url.clone()) else {
            let _ = done.send(Done::Saved {
                room,
                name,
                result: Err("That message has no file to save."),
            });
            return;
        };
        let (discord, done) = (discord.clone(), done.clone());
        tokio::spawn(async move {
            let result = discord
                .save_attachment(&url, &path, MAX_SAVE_BYTES)
                .await
                .map_err(|error| {
                    if error.is::<std::io::Error>() {
                        "Could not write the file. Choose another folder."
                    } else {
                        "Could not download the file from Discord. Try again."
                    }
                });
            let _ = done.send(Done::Saved { room, name, result });
        });
    }

    /// Downloads an attachment's picture for the clipboard: a GIF that plays
    /// from a video gives its still.
    pub fn copy(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        item: &str,
        index: usize,
    ) {
        let room = self.room.clone();
        let Some(url) = self.attachment(item, index).map(|attachment| {
            attachment
                .still_url
                .as_deref()
                .unwrap_or(&attachment.url)
                .to_owned()
        }) else {
            let _ = done.send(Done::Copied {
                room,
                picture: Err("This picture is no longer available."),
            });
            return;
        };
        let (discord, done) = (discord.clone(), done.clone());
        self.tasks.spawn(async move {
            let picture = discord
                .download_now(&url, MAX_PREVIEW_DOWNLOAD_BYTES)
                .await
                .map_err(|_| "Icebreak couldn't copy this picture. Save it instead.");
            let _ = done.send(Done::Copied { room, picture });
        });
    }

    /// Downloads an image attachment at viewing size, through Discord's media
    /// proxy, and decodes it for the viewer.
    pub fn view_image(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        request: u64,
        item: String,
        index: usize,
    ) {
        let room = self.room.clone();
        let Some(url) = self
            .attachment(&item, index)
            .and_then(|attachment| attachment.view_url.clone())
        else {
            let _ = done.send(Done::Image {
                request,
                room,
                item,
                index,
                picture: Err("This image is no longer available."),
            });
            return;
        };
        let (discord, done) = (discord.clone(), done.clone());
        self.tasks.spawn(async move {
            let size = (
                icebreak_model::chat::VIEW_WIDTH,
                icebreak_model::chat::VIEW_HEIGHT,
            );
            let picture = if let Some(kept) = super::super::render::cached_still(&url, size).await {
                Ok(kept)
            } else {
                match discord.download_now(&url, MAX_PREVIEW_DOWNLOAD_BYTES).await {
                    Ok(data) => tokio::task::spawn_blocking({
                        let url = url.clone();
                        move || super::super::render::decode(&url, &data, size)
                    })
                    .await
                    .ok()
                    .flatten()
                    .map(Arc::new)
                    .ok_or("Icebreak can't show this image. Save it to open it elsewhere."),
                    Err(error) => {
                        // The address stays out of the log: it names the attachment.
                        let status = error
                            .downcast_ref::<Refused>()
                            .map(|Refused(status)| status.as_u16());
                        let stalled = error.is::<Stalled>();
                        tracing::warn!(?status, stalled, "could not download an image to view");
                        Err(if stalled {
                            "Discord stopped sending this image. Try again."
                        } else {
                            "Icebreak couldn't download this image from Discord. Try again."
                        })
                    }
                }
            };
            let _ = done.send(Done::Image {
                request,
                room,
                item,
                index,
                picture,
            });
        });
    }

    pub(super) fn fetch_picture(
        &mut self,
        discord: &Discord,
        done: &UnboundedSender<Done>,
        url: String,
    ) {
        if !self.requested.insert(url.clone()) {
            return;
        }
        let (discord, done) = (discord.clone(), done.clone());
        let room = self.room.clone();
        self.tasks.spawn(async move {
            let picture = super::super::render::preview(&discord, &url).await;
            let _ = done.send(Done::Picture { room, url, picture });
        });
    }
}
