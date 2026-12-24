//! What a conversation about to show will have on screen, so its pictures
//! can be there with it (docs/client/navigation.md).

use super::*;
use icebreak_model::chat::{Attachment, Placement, continues_group};
use std::ops::Range;

/// The least a line of text and the head of a group take, in points.
const LINE: f32 = 20.0;
const HEAD: f32 = 24.0;
/// More text than this fits in no line, however wide the window.
const LINE_LENGTH: usize = 400;
/// The most a picture takes, as the timeline draws it.
const PICTURE: (f32, f32) = (400.0, 300.0);
const THUMBNAIL: f32 = 80.0;
const STICKER: f32 = 160.0;

/// Where a conversation opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpensAt {
    /// At its newest message.
    End,
    /// With this message at the top.
    Top(usize),
    /// With this message in the middle.
    Middle(usize),
}

/// How large the timeline draws `file`'s picture, which holds the place
/// until the picture comes; none for a file without one, or whose size
/// isn't known.
pub fn picture_size(file: &Attachment) -> Option<(f32, f32)> {
    let sticker = file.placement == Placement::Sticker;
    let size = file
        .dimensions
        .or_else(|| {
            let picture = file.preview.as_ref()?;
            Some((picture.width, picture.height))
        })
        .filter(|(width, height)| *width > 0 && *height > 0);
    let Some((width, height)) = size else {
        return (sticker && file.image).then_some((STICKER, STICKER));
    };
    let (width, height) = (width as f32, height as f32);
    let (most_wide, most_high) = match file.placement {
        Placement::Thumbnail(_) => (THUMBNAIL, THUMBNAIL),
        Placement::Sticker => (STICKER, STICKER),
        _ => PICTURE,
    };
    let scale = (most_wide / width).min(most_high / height).min(1.0);
    Some((width * scale, height * scale))
}

/// Whether `file`'s picture is still to come.
pub fn awaits_picture(file: &Attachment) -> bool {
    (file.image || (file.video && file.dimensions.is_some()))
        && !file.spoiler
        && !file.preview_failed
        && file.preview.is_none()
}

/// The least `message` takes on screen, under `before`.
pub fn least_height(before: Option<&ChatMessage>, message: &ChatMessage) -> f32 {
    if message.blocked || message.ignored {
        return LINE;
    }
    let lines: usize = message
        .body
        .lines()
        .map(|line| 1 + line.len() / LINE_LENGTH)
        .sum();
    let head = if before.is_some_and(|before| continues_group(before, message)) {
        0.0
    } else {
        HEAD
    };
    // Several pictures can sit beside each other.
    let picture = message
        .attachments
        .iter()
        .filter(|file| !file.spoiler)
        .filter_map(picture_size)
        .map(|(_, height)| height)
        .fold(0.0, f32::max);
    (head + lines as f32 * LINE + picture).max(LINE)
}

/// Whether the unread messages from `first` on certainly take more than
/// `height`. The line over the first starts a group at it.
pub fn overflows(messages: &[Arc<ChatMessage>], first: usize, height: f32) -> bool {
    let Some(message) = messages.get(first) else {
        return false;
    };
    let left = height - least_height(None, message);
    left <= 0.0 || down(messages, first + 1, left).1 <= 0.0
}

/// From `at` down until `height` is full: where that ends, and what's left.
fn down(messages: &[Arc<ChatMessage>], at: usize, mut height: f32) -> (usize, f32) {
    let mut end = at;
    while height > 0.0 && end < messages.len() {
        let before = end.checked_sub(1).map(|before| &*messages[before]);
        height -= least_height(before, &messages[end]);
        end += 1;
    }
    (end, height)
}

/// The same up from above `at`.
fn up(messages: &[Arc<ChatMessage>], at: usize, mut height: f32) -> (usize, f32) {
    let mut start = at;
    while height > 0.0 && start > 0 {
        start -= 1;
        let before = start.checked_sub(1).map(|before| &*messages[before]);
        height -= least_height(before, &messages[start]);
    }
    (start, height)
}

/// The messages that can be on screen in a view `height` high as the
/// conversation opens: every one that shows, and some around them.
pub fn in_view(messages: &[Arc<ChatMessage>], at: OpensAt, height: f32) -> Range<usize> {
    let (at, above) = match at {
        OpensAt::End => return up(messages, messages.len(), height).0..messages.len(),
        OpensAt::Top(at) => (at, LINE),
        OpensAt::Middle(at) => (at, height / 2.0),
    };
    let at = at.min(messages.len());
    let (end, short) = down(messages, at, height);
    // A view that reaches the newest message has more above.
    let (start, _) = up(messages, at, above.max(short + LINE));
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: usize, picture: Option<(u32, u32)>) -> Arc<ChatMessage> {
        Arc::new(ChatMessage {
            item: format!("d:{id}"),
            sender: "bob".into(),
            body: "hello".into(),
            attachments: picture
                .map(|size| Attachment {
                    name: "photo.png".into(),
                    size: None,
                    image: true,
                    dimensions: Some(size),
                    preview: None,
                    preview_failed: false,
                    placement: Placement::Message,
                    from_embed: false,
                    spoiler: false,
                    video: false,
                    audio: false,
                    gif: None,
                    url: None,
                    description: None,
                })
                .into_iter()
                .collect(),
            ..ChatMessage::default()
        })
    }

    #[test]
    fn a_picture_holds_the_place_it_will_take() {
        let of = |size| picture_size(&message(1, Some(size)).attachments[0]);
        assert_eq!(of((800, 600)), Some((400.0, 300.0)));
        assert_eq!(of((800, 200)), Some((400.0, 100.0)));
        assert_eq!(of((64, 32)), Some((64.0, 32.0)), "never drawn larger");
        assert_eq!(of((0, 0)), None);
    }

    #[test]
    fn the_view_opens_at_the_end_or_from_a_message() {
        let messages: Vec<_> = (0..100).map(|id| message(id, None)).collect();
        // Twenty points each, as one group.
        assert_eq!(in_view(&messages, OpensAt::End, 200.0), 90..100);
        assert_eq!(in_view(&messages, OpensAt::Top(40), 200.0), 39..50);
        assert_eq!(in_view(&messages, OpensAt::Middle(40), 200.0), 35..50);
        // Too few follow, so the view ends at the newest.
        assert_eq!(in_view(&messages, OpensAt::Top(98), 200.0), 89..100);
        assert!(overflows(&messages, 40, 200.0));
        assert!(!overflows(&messages, 98, 200.0));
        // The line over the first unread one starts a group at it.
        assert!(overflows(&messages, 98, 2.0 * LINE + HEAD));
    }

    #[test]
    fn pictures_leave_room_for_fewer_messages() {
        let messages: Vec<_> = (0..10).map(|id| message(id, Some((400, 300)))).collect();
        assert_eq!(in_view(&messages, OpensAt::End, 600.0), 8..10);
    }
}
