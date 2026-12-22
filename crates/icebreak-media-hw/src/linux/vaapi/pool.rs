//! Keep each AVFrame until Rune has finished reading its DMA-BUF. Only
//! release notifications cross threads. All VA operations stay on the worker.
use super::codec::Picture;
use crate::frame::{DmabufBuffer, Hold};
use anyhow::Result;
use libva::Display;
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

static NEXT: AtomicU64 = AtomicU64::new(1);

struct Slot {
    surface: u32,
    buffer: Arc<DmabufBuffer>,
    busy: Arc<()>,
    picture: Option<Picture>,
    retired: bool,
}

#[derive(Default)]
pub(super) struct Pool {
    slots: Vec<Slot>,
    forgotten: Vec<u64>,
}

impl Pool {
    pub(super) fn release(&mut self) {
        self.slots.retain_mut(|slot| {
            if Arc::strong_count(&slot.busy) == 1 {
                slot.picture = None;
                return !slot.retired;
            }
            true
        });
    }

    pub(super) fn ids(&self) -> impl Iterator<Item = u64> + '_ {
        self.slots
            .iter()
            .filter(|s| !s.retired)
            .map(|s| s.buffer.id)
    }

    pub(super) fn forgotten(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.forgotten)
    }

    pub(super) fn publish(&mut self, picture: Picture) -> Result<(Arc<DmabufBuffer>, Hold)> {
        let surface = picture.surface.id();
        let shown = picture.shown;
        if picture.changed
            || self
                .slots
                .iter()
                .any(|slot| !slot.retired && (slot.buffer.width, slot.buffer.height) != shown)
        {
            for slot in &mut self.slots {
                if !slot.retired {
                    slot.retired = true;
                    self.forgotten.push(slot.buffer.id);
                }
            }
            self.release();
        }
        let slot = if let Some(slot) = self
            .slots
            .iter_mut()
            .find(|s| !s.retired && s.surface == surface)
        {
            slot
        } else {
            let buffer = super::export::export(
                &picture.surface,
                shown,
                NEXT.fetch_add(1, Ordering::Relaxed),
            )?;
            self.slots.push(Slot {
                surface,
                buffer: Arc::new(buffer),
                busy: Arc::new(()),
                picture: None,
                retired: false,
            });
            self.slots.last_mut().expect("inserted a surface")
        };
        // A stream may show a picture again (VP9's and AV1's
        // show_existing_frame) while the window still holds it: the newer
        // frame refers to the same surface, so it can replace the older.
        slot.picture = Some(picture);
        let busy = slot.busy.clone();
        Ok((slot.buffer.clone(), Hold::new(move || drop(busy))))
    }

    #[cfg(test)]
    pub(super) fn surface(&self, id: u64) -> Option<(&Rc<Display>, &libva::Surface<()>)> {
        let picture = self
            .slots
            .iter()
            .find(|s| s.buffer.id == id)?
            .picture
            .as_ref()?;
        Some((picture.display(), &picture.surface))
    }
}

pub(super) fn exported_now(display: &Rc<Display>, (w, h): (u32, u32)) -> Result<DmabufBuffer> {
    let surface = super::nv12_surface(display, w, h)?;
    super::export::export(&surface, (w, h), 0)
}
