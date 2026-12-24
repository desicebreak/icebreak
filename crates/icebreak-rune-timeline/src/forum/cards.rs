//! A forum's posts as cards, in a list or a gallery, as Discord's client
//! draws them: pinned mark, tags, title, who wrote the first message and
//! what, the reaction most given, replies and how long ago.

use icebreak_app_state::{Action, ForumInfo, ForumPost, ForumPosts};
use icebreak_model::chat::ShownEmoji;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{self, tr};
use rune::{El, SurfaceFit, col, el, row, text};

use icebreak_rune_kit::{
    look::{Look, type_},
    window::Window,
};

/// The tags a list card shows, and a gallery card.
const SHOWN_TAGS: usize = 3;
const GALLERY_TAGS: usize = 2;
const PICTURE: f32 = 72.0;
const GALLERY_WIDTH: f32 = 250.0;
const GALLERY_COVER: f32 = 152.0;
const GALLERY_CARD: f32 = 286.0;

/// A post as its card shows it.
pub(super) struct Card {
    room: String,
    heading: Option<&'static str>,
    name: String,
    pinned: bool,
    new: bool,
    read: bool,
    tags: Vec<(String, Option<ShownEmoji>)>,
    more_tags: usize,
    /// Who wrote its first message, in their role colour, and its text.
    person: Option<(String, Option<u32>)>,
    text: String,
    reaction: Option<(ShownEmoji, String)>,
    replies: u64,
    time: String,
    picture: Option<(String, bool)>,
}

/// The cards for what a forum lists: a search's, or the active posts then
/// the older ones under their heading.
pub(super) fn list(
    _w: &Window,
    posts: &ForumPosts,
    info: &ForumInfo,
    by_creation: bool,
) -> Vec<Card> {
    let now = icebreak_text::clock::now_ms();
    let card = |post: &ForumPost| card(post, info, by_creation, now);
    match &posts.found {
        Some(Some(Ok(found))) => found.iter().map(card).collect(),
        Some(_) => Vec::new(),
        None => {
            let mut cards: Vec<Card> = posts.active.iter().map(card).collect();
            for (index, mut older) in posts.older.iter().map(card).enumerate() {
                if index == 0 {
                    older.heading = Some(tr("OLDER POSTS"));
                }
                cards.push(older);
            }
            cards
        }
    }
}

/// The pictures the cards and tags show.
pub(super) fn pictures(posts: &ForumPosts) -> Vec<String> {
    let mut urls = Vec::new();
    let all = posts
        .active
        .iter()
        .chain(&posts.older)
        .chain(posts.found.iter().flatten().flatten().flatten());
    for post in all {
        for tag in &post.tags {
            urls.extend(tag.emoji.iter().filter_map(|e| e.picture.clone()));
        }
        if let Some(Some(first)) = &post.starter {
            if !first.spoiler {
                urls.extend(first.picture.clone());
            }
            urls.extend(first.reaction.iter().filter_map(|(e, _)| e.picture.clone()));
        }
    }
    urls
}

fn card(post: &ForumPost, info: &ForumInfo, by_creation: bool, now: u64) -> Card {
    let thread = &post.thread;
    let starter = post.starter.as_ref();
    let first = starter.and_then(Option::as_ref);
    let (person, words) = match starter {
        Some(Some(first)) => (Some(&first.author), first.text.as_str()),
        Some(None) => (None, tr("Original message was deleted")),
        None => (None, ""),
    };
    let reaction = match first.and_then(|first| first.reaction.as_ref()) {
        Some((emoji, count)) => Some((emoji.clone(), count.to_string())),
        // A post without reactions offers the forum's own.
        None if first.is_some() => info.reaction.clone().map(|emoji| (emoji, String::new())),
        None => None,
    };
    let at = if by_creation {
        thread.created_ms
    } else {
        thread.active_ms
    };
    Card {
        room: thread.room.clone(),
        heading: None,
        name: thread.name.clone(),
        pinned: thread.pinned,
        new: post.new,
        read: thread.archived || (thread.opened && !thread.unread),
        tags: post
            .tags
            .iter()
            .take(SHOWN_TAGS)
            .map(|tag| (tag.name.clone(), tag.emoji.clone()))
            .collect(),
        more_tags: post.tags.len().saturating_sub(SHOWN_TAGS),
        person: person.map(|person| (person.name.clone(), person.color)),
        text: if person.is_some() && !words.is_empty() {
            format!(": {words}")
        } else {
            words.to_owned()
        },
        reaction,
        replies: thread.replies,
        time: ago(at, now),
        picture: first.and_then(|first| first.picture.clone().map(|url| (url, first.spoiler))),
    }
}

/// How long ago, as Discord's client words a thread's time.
fn ago(at_ms: u64, now_ms: u64) -> String {
    let seconds = now_ms.saturating_sub(at_ms) / 1000;
    match seconds {
        seconds if seconds < 60 => i18n::fill(tr("{}s ago"), &[&seconds]),
        seconds if seconds < 3600 => i18n::fill(tr("{}m ago"), &[&(seconds / 60)]),
        seconds if seconds < 86400 => i18n::fill(tr("{}h ago"), &[&(seconds / 3600)]),
        seconds if seconds <= 30 * 86400 => i18n::fill(tr("{}d ago"), &[&(seconds / 86400)]),
        seconds if seconds < 365 * 86400 => tr(">30d ago").into(),
        _ => tr(">1y ago").into(),
    }
}

/// The posts one under another.
pub(super) fn list_view(w: &Window, cards: &[Card]) -> El {
    let look = &w.look;
    let mut list = col().w_full().py(8.0).gap(8.0);
    for card in cards {
        if let Some(heading) = card.heading {
            list = list.child(
                text(heading)
                    .font(type_::HEADING)
                    .color(look.muted)
                    .px(16.0)
                    .pt(24.0),
            );
        }
        list = list.child(post_card(w, card));
    }
    list
}

/// The posts as a grid of cards as wide as they fit.
pub(super) fn gallery(w: &Window, cards: &[Card]) -> El {
    let mut grid = row().w_full().padding(16.0).gap(12.0).flex_wrap();
    for card in cards {
        grid = grid.child(gallery_card(w, card));
    }
    grid
}

fn emoji(w: &Window, emoji: &ShownEmoji, side: f32) -> El {
    w.icon(emoji.picture.as_deref(), side, 0.0)
        .unwrap_or_else(|| text(emoji.text.clone()).font(type_::SMALL))
}

fn tag_pill(w: &Window, name: &str, shown: Option<&ShownEmoji>) -> El {
    let look = &w.look;
    let mut pill = row()
        .h(20.0)
        .px(6.0)
        .gap(4.0)
        .items_center()
        .radius(10.0)
        .fill(look.field);
    if let Some(shown) = shown {
        pill = pill.child(emoji(w, shown, 14.0));
    }
    pill.child(
        text(name.to_owned())
            .font(type_::SMALL)
            .color(look.secondary),
    )
}

fn new_pill(look: &Look) -> El {
    row()
        .h(16.0)
        .px(5.0)
        .items_center()
        .radius(8.0)
        .fill(look.accent)
        .child(text(tr("NEW")).font(type_::SMALL).color(look.on_accent))
}

/// The reaction most given, and the replies and time.
fn foot(w: &Window, card: &Card, gallery: bool) -> El {
    let look = &w.look;
    let mut foot = row().gap(8.0).items_center().h(22.0);
    if let Some((shown, count)) = &card.reaction {
        let mut chip = row()
            .h(22.0)
            .px(6.0)
            .gap(4.0)
            .items_center()
            .radius(6.0)
            .fill(look.raised)
            .child(emoji(w, shown, 14.0));
        if !count.is_empty() {
            chip = chip.child(text(count.clone()).font(type_::SMALL).color(look.secondary));
        }
        foot = foot.child(chip);
    }
    foot = foot
        .child(icons::draw(&icons::FORUM, 14.0, look.muted))
        .child(
            text(card.replies.to_string())
                .font(type_::SMALL)
                .color(look.muted),
        );
    if gallery {
        foot.child(el().grow(1.0))
            .child(text(card.time.clone()).font(type_::SMALL).color(look.muted))
    } else {
        foot.child(text("•").font(type_::SMALL).color(look.faint))
            .child(text(card.time.clone()).font(type_::SMALL).color(look.muted))
    }
}

/// A picture, or its spoiler's stand-in.
fn picture(w: &Window, card: &Card, width: f32, height: f32, radius: f32) -> Option<El> {
    let look = &w.look;
    let (url, spoiler) = card.picture.as_ref()?;
    let shown = (!spoiler)
        .then(|| w.client.state().pictures.get(url.as_str()))
        .flatten()
        .and_then(|picture| icebreak_rune_kit::pictures::image_fit(picture, SurfaceFit::Fill))
        .map(|image| image.size(width, height).radius(radius));
    Some(shown.unwrap_or_else(|| {
        el().size(width, height)
            .radius(radius)
            .fill(look.raised)
            .center()
            .child(if *spoiler {
                text(tr("SPOILER")).font(type_::HEADING).color(look.muted)
            } else {
                text("")
            })
    }))
}

fn post_card(w: &Window, card: &Card) -> El {
    let look = &w.look;
    let ink = if card.read { look.muted } else { look.text };
    let room = card.room.clone();
    let mut words = col().grow(1.0).min_w(0.0).gap(6.0);
    if card.pinned || !card.tags.is_empty() {
        let mut tags = row().gap(6.0).items_center().h(20.0);
        if card.pinned {
            tags = tags.child(rune::icon(&icons::PIN, 14.0).color(look.muted));
        }
        for (name, shown) in &card.tags {
            tags = tags.child(tag_pill(w, name, shown.as_ref()));
        }
        if card.more_tags > 0 {
            tags = tags.child(
                text(format!("+{}", card.more_tags))
                    .font(type_::SMALL)
                    .color(look.muted),
            );
        }
        words = words.child(tags);
    }
    let mut title = row().gap(8.0).items_center().child(
        text(card.name.clone())
            .font(type_::TITLE)
            .color(ink)
            .truncate(),
    );
    if card.new {
        title = title.child(new_pill(look));
    }
    words = words.child(title);
    let mut said = row().h(18.0).items_center();
    if let Some((person, color)) = &card.person {
        said = said.child(
            text(person.clone())
                .font(type_::NAME)
                .color(color.map_or(ink, |color| look.name(color, look.raised)))
                .truncate(),
        );
    }
    said = said.child(
        text(card.text.clone())
            .font(type_::ROW)
            .color(ink)
            .truncate(),
    );
    words = words.child(said).child(foot(w, card, false));
    let mut content = row().w_full().gap(16.0).items_center().child(words);
    if let Some(cover) = picture(w, card, PICTURE, PICTURE, 8.0) {
        content = content.child(cover);
    }
    row().w_full().px(16.0).child(
        row()
            .key(format!("forum/post/{}", card.room))
            .role("button")
            .label(card.name.as_str())
            .focusable(true)
            .w_full()
            .padding(12.0)
            .pl(16.0)
            .h(if card.pinned || !card.tags.is_empty() {
                120.0
            } else {
                96.0
            })
            .items_center()
            .radius(8.0)
            .fill(look.hover)
            .hover(look.raised)
            .on_press(move |w: &mut Window| w.dispatch(Action::OpenAside(room.clone())))
            .child(content),
    )
}

fn gallery_card(w: &Window, card: &Card) -> El {
    let look = &w.look;
    let ink = if card.read { look.muted } else { look.text };
    let room = card.room.clone();
    let cover = picture(w, card, GALLERY_WIDTH - 12.0, GALLERY_COVER, 6.0).unwrap_or_else(|| {
        let mut preview = col()
            .w(GALLERY_WIDTH - 12.0)
            .h(GALLERY_COVER)
            .padding(12.0)
            .gap(4.0)
            .radius(6.0)
            .fill(look.sidebar);
        if let Some((person, color)) = &card.person {
            preview = preview.child(
                text(person.clone())
                    .font(type_::NAME)
                    .color(color.map_or(ink, |color| look.name(color, look.sidebar)))
                    .truncate(),
            );
        }
        let snippet = card.text.strip_prefix(": ").unwrap_or(&card.text);
        if !snippet.is_empty() {
            preview = preview.child(
                text(snippet.to_owned())
                    .font(type_::ROW)
                    .color(look.secondary)
                    .wrap(),
            );
        }
        preview
    });
    let mut title = row().gap(6.0).items_center().h(22.0);
    if card.pinned {
        title = title.child(rune::icon(&icons::PIN, 14.0).color(look.muted));
    }
    title = title.child(
        text(card.name.clone())
            .font(type_::TITLE)
            .color(ink)
            .truncate(),
    );
    if card.new {
        title = title.child(new_pill(look));
    }
    let mut body = col()
        .w_full()
        .grow(1.0)
        .px(10.0)
        .pt(8.0)
        .pb(10.0)
        .gap(6.0)
        .child(title);
    if !card.tags.is_empty() {
        let mut tags = row().gap(4.0).items_center().h(20.0);
        for (name, shown) in card.tags.iter().take(GALLERY_TAGS) {
            tags = tags.child(tag_pill(w, name, shown.as_ref()));
        }
        let hidden = card.more_tags + card.tags.len().saturating_sub(GALLERY_TAGS);
        if hidden > 0 {
            tags = tags.child(
                text(format!("+{hidden}"))
                    .font(type_::SMALL)
                    .color(look.muted),
            );
        }
        body = body.child(tags);
    }
    body = body.child(el().grow(1.0)).child(foot(w, card, true));
    col()
        .key(format!("forum/post/{}", card.room))
        .role("button")
        .label(card.name.as_str())
        .focusable(true)
        .w(GALLERY_WIDTH)
        .h(GALLERY_CARD)
        .radius(8.0)
        .fill(look.hover)
        .hover(look.raised)
        .on_press(move |w: &mut Window| w.dispatch(Action::OpenAside(room.clone())))
        .child(col().padding(6.0).pb(0.0).child(cover))
        .child(body)
}
