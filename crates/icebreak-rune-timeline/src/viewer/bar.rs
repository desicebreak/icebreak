//! What the viewer's bar holds: who sent the picture and what it is, and an
//! icon button, each with a tooltip, for everything one may do with it.

use icebreak_app_state::{Action, ViewedAttachment, Viewer};
use icebreak_model::chat::ChatMessage;
use icebreak_rune_kit::{
    icons, look::type_, times::WindowTimes, uploads::facts, widgets::avatar, window::Window,
};
use icebreak_text::i18n::{self, tr};
use rune::{El, Icon, Tx, col, el, row, text};

use crate::{
    gif_star,
    media_menu::{self, Act, Menu},
    message_menu::WindowMessageMenu2,
    viewer_zoom::WindowViewerZoom,
};

/// An icon button of the viewer.
pub(super) fn tool(w: &Window, key: &str, icon: &'static Icon, label: &str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .size(w.tap(36.0), w.tap(36.0))
        .center()
        .radius(8.0)
        .hover(w.look.hover)
        .child(icons::draw(icon, 20.0, w.look.secondary))
}

/// A button that copies: a tick once it has.
fn copier(
    w: &Window,
    viewer: &Viewer,
    key: &'static str,
    icon: &'static Icon,
    label: &str,
    copy: impl Fn(&mut Window, &mut Tx) + 'static,
) -> El {
    let this = (viewer.request, viewer.index, key);
    let done = w.areas.messages.zoom.copied == Some(this);
    let button = if done {
        tool(w, key, &icons::CHECK, tr("Copied"))
    } else {
        tool(w, key, icon, label)
    };
    button.on_press(move |w: &mut Window, tx: &mut Tx| {
        copy(w, tx);
        w.areas.messages.zoom.copied = Some(this);
    })
}

/// The id Discord gives an attachment, which its address holds:
/// `…/attachments/<channel>/<attachment>/<name>`.
fn attachment_id(url: &str) -> Option<&str> {
    let (_, rest) = url.split_once("/attachments/")?;
    let mut parts = rest.split('/');
    let digits = |part: &&str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    parts.next().filter(digits)?;
    let id = parts.next().filter(digits)?;
    parts.next().map(|_| id)
}

/// The buttons in their groups: the picture's own, its message's, its id.
fn groups(w: &Window, viewer: &Viewer, zoomed: bool) -> Vec<Vec<El>> {
    let (zoom, label) = if zoomed {
        (&icons::ZOOM_OUT, tr("Zoom Out"))
    } else {
        (&icons::ZOOM_IN, tr("Zoom In"))
    };
    let mut groups = vec![vec![
        tool(w, "viewer/zoom", zoom, label).on_press(|w: &mut Window| w.viewer_toggle()),
    ]];
    let message = w.client.state().message(&viewer.item);
    let Some((message, file)) =
        message.and_then(|m| m.attachments.get(viewer.index).map(|file| (m, file)))
    else {
        return groups;
    };

    let menu = Menu {
        item: viewer.item.clone(),
        index: viewer.index,
        at: (0.0, 0.0),
        video: false,
    };
    let act = |key: &str, icon, label: &str, act: Act| {
        let menu = menu.clone();
        tool(w, key, icon, label)
            .on_press(move |w: &mut Window, tx: &mut Tx| media_menu::run(w, tx, act, &menu))
    };
    let link = file.url.is_some();
    let mut own = Vec::new();
    if let Some(gif) = &file.gif {
        let icon = if w.client.state().is_favorite_gif(&gif.url) {
            &icons::STAR_FILLED
        } else {
            &icons::STAR
        };
        let label = gif_star::label(w, &gif.url);
        own.push(
            act("viewer/favorite", icon, label, Act::Favorite).on_hover_change(
                |w: &mut Window, inside, _: &mut Tx| {
                    if inside {
                        gif_star::want(w);
                    }
                },
            ),
        );
    }
    if link {
        for (key, icon, label, act) in [
            (
                "viewer/copy-image",
                &icons::COPY,
                tr("Copy Image"),
                Act::CopyImage,
            ),
            (
                "viewer/copy-link",
                &icons::CHAIN,
                tr("Copy Media Link"),
                Act::CopyLink,
            ),
        ] {
            let menu = menu.clone();
            own.push(copier(w, viewer, key, icon, label, move |w, tx| {
                media_menu::run(w, tx, act, &menu);
            }));
        }
    }
    own.push(act("viewer/save", &icons::DOWNLOAD, tr("Save"), Act::Save));
    // A phone's own sheet, where there is one to open.
    if w.can_share() {
        own.push(act("viewer/share", &icons::SHARE, tr("Share"), Act::Share));
    }
    if link {
        let menu = menu.clone();
        let open = tool(w, "viewer/open-link", &icons::LINK, tr("Open in Browser"));
        own.push(open.on_press(move |w: &mut Window, tx: &mut Tx| {
            w.dispatch(Action::CloseImage);
            media_menu::run(w, tx, Act::OpenLink, &menu);
        }));
    }
    groups.push(own);

    // The message's, as its menu does them, out of the viewer.
    let of_message = |key: &str, icon, label: &str, letter: &'static str| {
        let item = viewer.item.clone();
        tool(w, key, icon, label).on_press(move |w: &mut Window, tx: &mut Tx| {
            w.dispatch(Action::CloseImage);
            w.message_key_act(&item, letter, tx);
        })
    };
    let mut messages = Vec::new();
    if message.can_reply && !message.deleted {
        messages.push(of_message("viewer/reply", &icons::REPLY, tr("Reply"), "R"));
    }
    if message.can_forward && !message.deleted {
        messages.push(of_message(
            "viewer/forward",
            &icons::FORWARD,
            tr("Forward"),
            "F",
        ));
    }
    // A thread beside the channel has its message on screen already.
    if !crate::aside::holds(w, &viewer.item) {
        let item = viewer.item.clone();
        let jump = tool(
            w,
            "viewer/jump",
            &icons::MESSAGE_CIRCLE,
            tr("Jump to Message"),
        );
        messages.push(jump.on_press(move |w: &mut Window| {
            w.dispatch(Action::CloseImage);
            w.dispatch(Action::Jump(item.clone()));
        }));
    }
    groups.push(messages);

    // A linked picture is no attachment, whatever its address looks like.
    let attached = file.url.as_deref().filter(|_| !file.from_embed);
    if let Some(id) = attached.and_then(attachment_id) {
        let id = id.to_owned();
        let label = tr("Copy Attachment ID");
        groups.push(vec![copier(
            w,
            viewer,
            "viewer/copy-id",
            &icons::ID,
            label,
            move |_, tx| tx.copy(&id),
        )]);
    }
    groups.retain(|group| !group.is_empty());
    groups
}

/// Every button, a line between the groups; on a phone over as many rows as
/// they need.
pub(super) fn buttons(w: &Window, viewer: &Viewer, zoomed: bool) -> El {
    let look = &w.look;
    let bar = row()
        .key("viewer/actions")
        .padding(2.0)
        .gap(2.0)
        .radius(10.0)
        .fill(look.raised)
        .items_center();
    if w.compact() {
        return bar
            .max_w_full()
            .flex_wrap()
            .justify_center()
            .children(groups(w, viewer, zoomed).into_iter().flatten());
    }
    let mut bar = bar;
    for (at, group) in groups(w, viewer, zoomed).into_iter().enumerate() {
        if at > 0 {
            bar = bar.child(el().w(1.0).h(20.0).mx(4.0).fill(look.line));
        }
        bar = bar.children(group);
    }
    bar
}

/// What the picture is: its place among the message's, type, size across
/// and size on disk.
fn details(viewer: &Viewer, message: Option<&ChatMessage>) -> String {
    let file = message.and_then(|m| m.attachments.get(viewer.index));
    let shown = match viewer.pictures.get(&viewer.index) {
        Some(Some(Ok(picture))) => Some((picture.width, picture.height)),
        _ => None,
    };
    let held: Option<&ViewedAttachment> = viewer.attachments.get(viewer.index);
    let what = facts(
        held.map_or("", |file| file.name.as_str()),
        file.and_then(|file| file.dimensions).or(shown),
        held.and_then(|file| file.size),
    );
    let images = super::images(message);
    let place = images.iter().position(|at| *at == viewer.index);
    match place.filter(|_| images.len() > 1) {
        Some(at) => {
            let (at, all) = ((at + 1).to_string(), images.len().to_string());
            let place = i18n::fill(tr("{} of {}"), &[&at, &all]);
            format!("{place} · {what}")
        }
        None => what,
    }
}

/// Who sent the picture and when, over its file's name and details.
pub(super) fn sender(w: &Window, viewer: &Viewer, message: Option<&ChatMessage>) -> El {
    let look = &w.look;
    let line = |words: String, style, ink| text(words).font(style).color(ink).truncate();
    let name = message
        .and_then(|m| m.attachments.get(viewer.index))
        .map_or("", |file| file.name.as_str())
        .to_owned();
    let details = text(details(viewer, message))
        .font(type_::SMALL)
        .color(look.secondary)
        .key("viewer/details");
    // They stay whole beside a long name, where there is room for both.
    let details = if w.compact() {
        details.truncate()
    } else {
        details
    };
    let mut words = col().grow(1.0).min_w(0.0);
    let Some(message) = message else {
        return words
            .child(line(name, type_::NAME, look.text))
            .child(details);
    };
    let about = if w.compact() { col() } else { row().gap(8.0) };
    words = words
        .child(
            row()
                .min_w(0.0)
                .gap(8.0)
                .items_center()
                .child(line(message.author.clone(), type_::NAME, look.text))
                .child(line(w.sent_time(message), type_::SMALL, look.muted)),
        )
        .child(
            about
                .min_w(0.0)
                .child(line(name, type_::SMALL, look.text).min_w(0.0))
                .child(details),
        );
    row()
        .grow(1.0)
        .min_w(0.0)
        .gap(10.0)
        .items_center()
        .child(avatar(
            w,
            message.avatar.as_deref(),
            &message.author,
            36.0,
            None,
            look.rail,
        ))
        .child(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_attachments_id_is_read_from_its_address() {
        let id = attachment_id;
        let cdn = "https://cdn.discordapp.com/attachments/12/345/cat.png?ex=1";
        assert_eq!(id(cdn), Some("345"));
        assert_eq!(id("https://example.org/cat.png"), None);
        assert_eq!(id("https://example.org/attachments/a/b/c"), None);
    }
}
