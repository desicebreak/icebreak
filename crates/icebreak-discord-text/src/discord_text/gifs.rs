//! The GIF picker's commands: trending terms, searches, suggestions, the
//! account's favourites, and the pictures the picker shows.

use super::*;
use crate::discord::Turns;
use icebreak_discord_api::media_policy;
use icebreak_model::chat::{FavoriteGif, Gif, GifCategory};
use std::sync::LazyLock;
use tokio::sync::{Semaphore, watch};

mod ahead;
mod favorites;
mod library;
mod pictures;

use ahead::{keep_home_pictures, kept_gif, kept_home, now_ms, thumbnail};
pub(crate) use favorites::favorite_gif;
pub(super) use favorites::favorites;
use favorites::{favorite, gif};
use pictures::{
    KEPT_AS_IS, KEPT_UNMADE, MAX_FAVORITE_BYTES, NoDownload, decode_held, download_gif,
    favorite_picture, picture,
};

/// The largest GIF picture the picker downloads. A favourite from another
/// client may be a full-size `.gif`.
const MAX_GIF_BYTES: usize = 8 * 1024 * 1024;
/// Keep download buffers and blocking decodes bounded during fast scrolling.
/// What the list shows now goes first, and what nobody has scrolled to yet
/// after everything a tile waits for.
static PICTURE_TURNS: LazyLock<Arc<Turns>> =
    LazyLock::new(|| Turns::new(if media_policy::PHONE { 4 } else { 8 }));

/// A tile can leave while it waits. Cancellation wins even if `turn` has just
/// come.
async fn unless_cancelled<T>(
    turn: impl Future<Output = Option<T>>,
    cancelled: &mut watch::Receiver<bool>,
) -> Option<T> {
    tokio::select! {
        biased;
        _ = cancelled.wait_for(|cancelled| *cancelled) => None,
        turn = turn => turn,
    }
}

/// Carries out a GIF picker command, or gives back any other.
pub(super) fn command(
    command: Command,
    discord: Result<&Discord, &str>,
    events: &UnboundedSender<Event>,
) -> Option<Command> {
    let Command::Expressions(command) = command else {
        return Some(command);
    };
    let discord = match (&command, discord) {
        (
            ExpressionCommand::GifCategories
            | ExpressionCommand::Gifs(_)
            | ExpressionCommand::GifSuggestions(_)
            | ExpressionCommand::GifPicked { .. }
            | ExpressionCommand::FavoriteGifs
            | ExpressionCommand::SetFavoriteGifs(_)
            | ExpressionCommand::SetFavoriteEmojis(_)
            | ExpressionCommand::SetFavoriteStickers(_)
            | ExpressionCommand::GifPicture { .. }
            | ExpressionCommand::PrefetchFavorites { .. },
            Ok(discord),
        ) => discord.clone(),
        (ExpressionCommand::GifCategories, Err(why)) => {
            let _ = events.send(Event::Expressions(ExpressionEvent::GifCategories(Err(
                why.into()
            ))));
            return None;
        }
        (ExpressionCommand::Gifs(query), Err(why)) => {
            let _ = events.send(Event::Expressions(ExpressionEvent::Gifs {
                query: query.clone(),
                result: Err(why.into()),
            }));
            return None;
        }
        (ExpressionCommand::FavoriteGifs, Err(why)) => {
            let _ = events.send(Event::Expressions(ExpressionEvent::FavoriteGifs(Err(
                why.into()
            ))));
            return None;
        }
        (
            ExpressionCommand::GifSuggestions(_)
            | ExpressionCommand::GifPicked { .. }
            | ExpressionCommand::SetFavoriteGifs(_)
            | ExpressionCommand::SetFavoriteEmojis(_)
            | ExpressionCommand::SetFavoriteStickers(_)
            | ExpressionCommand::GifPicture { .. }
            | ExpressionCommand::PrefetchFavorites { .. },
            Err(_),
        ) => return None,
        _ => return Some(Command::Expressions(command)),
    };
    let events = events.clone();
    match command {
        ExpressionCommand::GifCategories => {
            tokio::spawn(async move {
                // The home Discord last answered shows at once, and one answered
                // within a day is shown without asking again: its terms are
                // trending ones, which move daily.
                let kept =
                    tokio::task::spawn_blocking(icebreak_discord_api::cache::gif_home_answer)
                        .await
                        .ok()
                        .flatten();
                if let Some(home) = &kept {
                    let (categories, preview) = kept_home(home);
                    let _ = events.send(Event::Expressions(ExpressionEvent::GifCategories(Ok((
                        categories, preview,
                    )))));
                    if icebreak_discord_api::cache::gif_home_is_fresh(home.fetched) {
                        let urls = home
                            .terms
                            .iter()
                            .map(|term| term.src.clone())
                            .chain(home.preview.iter().map(|gif| gif.src.clone()))
                            .collect();
                        keep_home_pictures(&discord, urls, &events).await;
                        return;
                    }
                }
                match discord.gifs_trending().await {
                    Ok(trending) => {
                        let categories = trending
                            .categories
                            .iter()
                            .map(|category| GifCategory {
                                name: category.name.clone(),
                                src: category.src.clone(),
                            })
                            .collect();
                        let home = icebreak_discord_api::cache::KeptHome {
                            fetched: now_ms(),
                            terms: trending
                                .categories
                                .iter()
                                .map(|category| icebreak_discord_api::cache::KeptTerm {
                                    name: category.name.clone(),
                                    src: category.src.clone(),
                                })
                                .collect(),
                            preview: trending.preview.as_ref().map(kept_gif),
                        };
                        let _ = tokio::task::spawn_blocking(move || {
                            icebreak_discord_api::cache::keep_gif_home_answer(&home);
                        })
                        .await;
                        let preview = trending.preview.map(gif);
                        let cover = preview.as_ref().map(|gif| gif.src.clone());
                        let _ = events.send(Event::Expressions(ExpressionEvent::GifCategories(
                            Ok((categories, preview)),
                        )));
                        let urls = trending
                            .categories
                            .into_iter()
                            .map(|category| category.src)
                            .chain(cover)
                            .collect();
                        keep_home_pictures(&discord, urls, &events).await;
                    }
                    // A kept home still shows when Discord can't be asked.
                    Err(error) if kept.is_some() => {
                        tracing::debug!(%error, "could not refresh the GIF picker's home");
                    }
                    Err(error) => {
                        let _ = events.send(Event::Expressions(ExpressionEvent::GifCategories(
                            Err(format!("Couldn't load GIFs: {error}")),
                        )));
                    }
                }
            });
        }
        ExpressionCommand::Gifs(query) => {
            // The pointer crossing the terms' cards searches for each it
            // rests on; the picker takes only the last one's answer.
            let asked = discord.gif_searches.ask();
            tokio::spawn(async move {
                let Some(_turn) = asked.turn().await else {
                    return;
                };
                let found = match &query {
                    Some(query) => discord.gifs_search(query).await,
                    None => discord.gifs_trending_gifs().await,
                };
                let result = found
                    .map(|gifs| gifs.into_iter().map(gif).collect())
                    .map_err(|error| format!("Couldn't load GIFs: {error}"));
                let _ = events.send(Event::Expressions(ExpressionEvent::Gifs { query, result }));
            });
        }
        ExpressionCommand::GifSuggestions(query) => {
            tokio::spawn(async move {
                // As Discord's client asks: five, which show under the results.
                match discord.gifs_suggest(&query, 5).await {
                    Ok(terms) => {
                        let _ = events.send(Event::Expressions(ExpressionEvent::GifSuggestions {
                            query,
                            terms,
                        }));
                    }
                    Err(error) => tracing::debug!(%error, "could not suggest GIF searches"),
                }
            });
        }
        ExpressionCommand::GifPicked { id, query } => {
            tokio::spawn(async move {
                if let Err(error) = discord.gif_select(&id, &query).await {
                    tracing::debug!(%error, "could not report the GIF picked");
                }
            });
        }
        ExpressionCommand::FavoriteGifs => {
            tokio::spawn(async move {
                if let Some(kept) = discord.kept_favorite_gifs().await {
                    let kept: Vec<FavoriteGif> = kept.into_iter().map(favorite).collect();
                    // Before the list, so that it never shows them.
                    let urls: Vec<String> = kept.iter().map(|gif| gif.src.clone()).collect();
                    let missing = tokio::task::spawn_blocking(move || library::missing(&urls));
                    let _ = events.send(Event::Expressions(ExpressionEvent::MissingFavoriteGifs(
                        missing.await.unwrap_or_default(),
                    )));
                    let _ =
                        events.send(Event::Expressions(ExpressionEvent::KeptFavoriteGifs(kept)));
                }
                let result = match discord.favorite_gifs_and_emojis().await {
                    Ok((favorites, emojis)) => {
                        let _ = events.send(Event::Expressions(ExpressionEvent::DiscordEmojis(
                            super::account::emojis(emojis),
                        )));
                        Ok(favorites.into_iter().map(favorite).collect())
                    }
                    Err(error) => Err(format!("Couldn't load your favourite GIFs: {error}")),
                };
                let _ = events.send(Event::Expressions(ExpressionEvent::FavoriteGifs(result)));
            });
        }
        ExpressionCommand::SetFavoriteGifs(favorites) => {
            tokio::spawn(async move {
                let kept: Vec<icebreak_discord_proto::gifs::Favorite> = favorites
                    .into_iter()
                    .map(|favorite| icebreak_discord_proto::gifs::Favorite {
                        url: favorite.url,
                        src: favorite.src,
                        video: favorite.video,
                        width: favorite.width,
                        height: favorite.height,
                        order: favorite.order,
                    })
                    .collect();
                if let Err(error) = discord.set_favorite_gifs(kept).await {
                    let _ = events.send(Event::Error(format!(
                        "Couldn't save your favourite GIFs: {error}"
                    )));
                }
            });
        }
        ExpressionCommand::SetFavoriteStickers(favorites) => {
            tokio::spawn(async move {
                if let Err(error) = discord.set_favorite_stickers(&favorites).await {
                    let _ = events.send(Event::Error(format!(
                        "Couldn't save your favourite stickers: {error}"
                    )));
                }
            });
        }
        ExpressionCommand::SetFavoriteEmojis(favorites) => {
            tokio::spawn(async move {
                if let Err(error) = discord.set_favorite_emojis(&favorites).await {
                    let _ = events.send(Event::Error(format!(
                        "Couldn't save your favourite emoji: {error}"
                    )));
                }
            });
        }
        ExpressionCommand::PrefetchFavorites { urls, decode } => {
            let asked = discord.favorite_gif_lists.ask();
            tokio::spawn(library::keep_favorites(
                discord, urls, decode, events, asked,
            ));
        }
        ExpressionCommand::GifPicture {
            url,
            width,
            height,
            favorite,
            urgency,
            mut cancelled,
        } => {
            tokio::spawn(async move {
                let turn = PICTURE_TURNS.take(&urgency);
                let Some(_turn) = unless_cancelled(turn, &mut cancelled).await else {
                    return;
                };
                let picture = if favorite {
                    favorite_picture(&discord, &url, width, height, &mut cancelled).await
                } else {
                    picture(&discord, &url, width, height, &cancelled).await
                };
                // Keep the permit until a blocking decode ends, including
                // when its tile stopped needing the result in the meantime.
                if *cancelled.borrow() {
                    return;
                }
                let _ = events.send(Event::Expressions(ExpressionEvent::GifPicture {
                    url,
                    picture: picture.map(Arc::new),
                }));
            });
        }
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests;
