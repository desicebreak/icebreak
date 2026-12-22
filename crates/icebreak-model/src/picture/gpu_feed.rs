//! A feed whose pictures a decoder on the GPU keeps there, and one whose
//! video nothing here decodes.

use std::sync::{Arc, Mutex, atomic::Ordering};

use super::{Feed, Shared, frame_made};
use crate::frames::Frames;

impl Feed {
    /// As [`Self::watched`], with `frames` beside it for the pictures a
    /// decoder on the GPU sends, which never come through the feed's own
    /// buffers.
    pub fn watched_on_gpu(shown: Arc<tokio::sync::Notify>, frames: Arc<Frames>) -> Self {
        Self(Arc::new(Shared {
            shown: Some(shown),
            gpu: Mutex::new(Some(frames)),
            ..Shared::default()
        }))
    }

    /// The frames a decoder on the GPU sends its pictures to, if it has any.
    pub fn gpu_frames(&self) -> Option<Arc<Frames>> {
        self.0
            .gpu
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Takes the feed's GPU pictures from `frames` from now on, or none.
    pub fn set_gpu_frames(&self, frames: Option<Arc<Frames>>) {
        let replaced = std::mem::replace(
            &mut *self
                .0
                .gpu
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
            frames,
        );
        // Dropped out of the lock: it lets go of pictures.
        drop(replaced);
    }

    /// Whether nothing here decodes its video.
    pub fn undecodable(&self) -> bool {
        self.0.undecodable.load(Ordering::Relaxed)
    }

    /// Says whether nothing here decodes its video, for the UI to say so.
    pub fn set_undecodable(&self, undecodable: bool) {
        if self.0.undecodable.swap(undecodable, Ordering::Relaxed) != undecodable {
            frame_made();
        }
    }
}
