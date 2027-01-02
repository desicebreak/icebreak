//! Icebreak: images the GPU is done with, kept a moment for the next of the same shape.
//!
//! A window that scrolls lets its full-size targets go and makes them again many times a
//! second, and a phone's driver takes milliseconds to allocate one (`vkAllocateMemory` of
//! 18 MiB on an Adreno), which makes that frame late. An image given back here is taken by the
//! next `create_texture` of the same shape, with its memory. What's in it is never read: a
//! texture starts from `VK_IMAGE_LAYOUT_UNDEFINED` either way.
//!
//! At most [`MOST_BYTES`] stay, the oldest going first, each for [`KEPT`], and none once the
//! window rests.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::allocator::VulkanAllocation;
use super::device::VulkanDeviceShared;
use super::{lock_unpoison, vk_ffi as vk};
use crate::types::{Extent3d, TextureDimension, TextureFormat, TextureUsages};

/// Smaller ones come from slabs, which cost nothing to take from.
pub(crate) const LEAST_BYTES: u64 = super::DEDICATED_THRESHOLD;
/// Two targets of a 4K window, or three of a phone's.
const MOST_BYTES: u64 = 64 << 20;
const KEPT: Duration = Duration::from_secs(2);

/// All that `vkCreateImage` is given for a texture.
#[derive(Clone, PartialEq)]
pub struct ImageShape {
    pub(crate) format: TextureFormat,
    pub(crate) extent: Extent3d,
    pub(crate) mip_level_count: u32,
    pub(crate) sample_count: u32,
    pub(crate) dimension: TextureDimension,
    pub(crate) usage: TextureUsages,
    pub(crate) view_formats: Arc<[TextureFormat]>,
}

pub(crate) type SpareImages = Spares<ImageShape, (vk::Image, VulkanAllocation)>;

impl VulkanDeviceShared {
    /// A spare image of `shape`, bound to its memory, which no submission uses.
    pub(crate) fn take_spare_image(&self, shape: &ImageShape) -> Option<(vk::Image, VulkanAllocation)> {
        lock_unpoison(&self.spare_images).take(shape)
    }

    /// Keeps an image no submission uses any more, or destroys it.
    pub(crate) fn retire_image(&self, shape: ImageShape, raw: vk::Image, allocation: VulkanAllocation) {
        let bytes = allocation.size();
        let gone = if bytes < LEAST_BYTES
            || shape.usage.contains(TextureUsages::TRANSIENT_ATTACHMENT)
            || self.is_hardware_lost()
        {
            vec![(raw, allocation)]
        } else {
            lock_unpoison(&self.spare_images).keep(shape, bytes, (raw, allocation), Instant::now())
        };
        self.destroy_images(gone);
    }

    /// Lets go of spare images: those kept long enough, or `all`.
    pub(crate) fn trim_spare_images(&self, all: bool) {
        let gone = {
            let mut spares = lock_unpoison(&self.spare_images);
            if all { spares.drain() } else { spares.expire(Instant::now()) }
        };
        self.destroy_images(gone);
    }

    fn destroy_images(&self, images: Vec<(vk::Image, VulkanAllocation)>) {
        for (raw, allocation) in images {
            // SAFETY: the submissions using `raw` have completed (or the device is lost).
            unsafe { self.raw.destroy_image(raw) };
            // SAFETY: `allocation` belongs to `self.allocator` on live `self.raw`.
            unsafe { self.allocator.free(&self.raw, allocation) };
        }
    }
}

struct Spare<K, T> {
    shape: K,
    bytes: u64,
    since: Instant,
    image: T,
}

/// Spare images by shape, oldest first.
pub(crate) struct Spares<K, T> {
    held: VecDeque<Spare<K, T>>,
    bytes: u64,
}

impl<K, T> Default for Spares<K, T> {
    fn default() -> Self { Self { held: VecDeque::new(), bytes: 0 } }
}

impl<K: PartialEq, T> Spares<K, T> {
    /// The newest image of `shape`.
    pub(crate) fn take(&mut self, shape: &K) -> Option<T> {
        let at = self.held.iter().rposition(|spare| spare.shape == *shape)?;
        let spare = self.held.remove(at)?;
        self.bytes -= spare.bytes;
        Some(spare.image)
    }

    /// Keeps `image`, and gives back those to destroy for it.
    pub(crate) fn keep(&mut self, shape: K, bytes: u64, image: T, now: Instant) -> Vec<T> {
        if bytes > MOST_BYTES { return vec![image]; }
        let mut gone = self.expire(now);
        while self.bytes + bytes > MOST_BYTES {
            let Some(oldest) = self.pop() else { break };
            gone.push(oldest);
        }
        self.bytes += bytes;
        self.held.push_back(Spare { shape, bytes, since: now, image });
        gone
    }

    /// Those nothing asked for in time.
    pub(crate) fn expire(&mut self, now: Instant) -> Vec<T> {
        let mut gone = Vec::new();
        while self.held.front().is_some_and(|spare| now.saturating_duration_since(spare.since) >= KEPT) {
            gone.extend(self.pop());
        }
        gone
    }

    pub(crate) fn drain(&mut self) -> Vec<T> {
        self.bytes = 0;
        self.held.drain(..).map(|spare| spare.image).collect()
    }

    fn pop(&mut self) -> Option<T> {
        let spare = self.held.pop_front()?;
        self.bytes -= spare.bytes;
        Some(spare.image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: u64 = 1 << 20;

    #[test]
    fn an_image_is_taken_by_the_next_of_its_shape() {
        let now = Instant::now();
        let mut spares = Spares::default();
        assert!(spares.keep("window", 18 * MIB, 1, now).is_empty());
        assert!(spares.keep("window", 18 * MIB, 2, now).is_empty());
        assert_eq!(spares.take(&"picture"), None);
        assert_eq!(spares.take(&"window"), Some(2));
        assert_eq!(spares.take(&"window"), Some(1));
        assert_eq!((spares.take(&"window"), spares.bytes), (None, 0));
    }

    #[test]
    fn the_oldest_goes_for_room_and_all_go_in_time() {
        let now = Instant::now();
        let mut spares = Spares::default();
        for image in 1..=3 {
            assert!(spares.keep("window", 20 * MIB, image, now).is_empty());
        }
        assert_eq!(spares.keep("window", 20 * MIB, 4, now), [1]);
        assert_eq!(spares.keep("huge", 65 * MIB, 5, now), [5]);
        assert!(spares.expire(now + KEPT / 2).is_empty());
        assert_eq!(spares.expire(now + KEPT), [2, 3, 4]);
        assert_eq!(spares.bytes, 0);
    }
}
