//! The full images asked for, before or as the viewer opens on them, so that
//! it opens on the image itself: one the pointer rests on, and the shown
//! one's neighbours (docs/client/timeline.md).

use std::{collections::VecDeque, sync::Arc};

use icebreak_model::chat::Picture;

/// How many that came are kept: the one shown, both beside it, and the next
/// one pointed at.
const KEPT: usize = 4;

struct Asked {
    request: u64,
    room: String,
    item: String,
    index: usize,
    /// The file it was, as an edit may put another in its place.
    url: Option<String>,
    /// None while it downloads.
    picture: Option<Arc<Picture>>,
}

/// Full images on their way or here, oldest first.
#[derive(Default)]
pub struct ImagesAhead(VecDeque<Asked>);

impl ImagesAhead {
    /// The image, or none inside while it downloads; none when it's yet to
    /// be asked for.
    pub fn find(
        &self,
        item: &str,
        index: usize,
        url: Option<&str>,
    ) -> Option<Option<Arc<Picture>>> {
        self.0
            .iter()
            .find(|asked| asked.item == item && asked.index == index && asked.url.as_deref() == url)
            .map(|asked| asked.picture.clone())
    }

    pub fn ask(
        &mut self,
        request: u64,
        room: String,
        item: String,
        index: usize,
        url: Option<String>,
    ) {
        self.0
            .retain(|asked| asked.item != item || asked.index != index);
        self.0.push_back(Asked {
            request,
            room,
            item,
            index,
            url,
            picture: None,
        });
    }

    /// Takes what came of `request`; false when nothing waits for it any
    /// more. One that failed is asked for again next time.
    pub fn came(
        &mut self,
        request: u64,
        item: &str,
        index: usize,
        result: Result<&Arc<Picture>, &'static str>,
    ) -> bool {
        let Some(at) = self
            .0
            .iter()
            .position(|asked| (asked.request, &*asked.item, asked.index) == (request, item, index))
        else {
            return false;
        };
        let Some(mut asked) = self.0.remove(at) else {
            return false;
        };
        if let Ok(picture) = result {
            asked.picture = Some(picture.clone());
            self.0.push_back(asked);
            let here = |asked: &Asked| asked.picture.is_some();
            if self.0.iter().filter(|asked| here(asked)).count() > KEPT
                && let Some(oldest) = self.0.iter().position(here)
            {
                self.0.remove(oldest);
            }
        }
        true
    }

    /// Lets go of those that came; those on their way still come.
    pub fn let_go(&mut self) {
        self.0.retain(|asked| asked.picture.is_none());
    }

    /// Forgets those of `room`, which closed: its downloads stop with it.
    pub fn close(&mut self, room: &str) {
        self.0.retain(|asked| asked.room != room);
    }

    pub fn clear(&mut self) {
        self.0 = VecDeque::new();
    }
}
