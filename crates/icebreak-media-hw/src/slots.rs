//! The pictures a stream worker on Windows and its window hand between them:
//! four slots in memory both see, each naming a shared texture and saying
//! whose turn it is. The worker never waits, and the newest picture wins:
//! it writes a free slot, or else the oldest one the window hasn't taken.
//! The window takes the newest and frees any older. A slot the window has
//! taken is written again only once the window says it has read it.
//!
//! Only atomics, so both processes may touch it at once; on no platform's
//! API, so these rules are tested everywhere.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use crate::{
    color::{Color, Gamut, Matrix, Range, Transfer},
    frame::Orientation,
};

/// One the window draws from, one it just took, one waiting and one the
/// worker writes.
pub const SLOTS: usize = 4;
/// The most pixels a side of a shared picture may have.
pub const MOST_SIDE: u32 = 8192;

/// A slot's state is its picture's number above these.
const FREE: u64 = 0;
const WRITING: u64 = 1;
const PUBLISHED: u64 = 2;
const TAKEN: u64 = 3;
const KIND: u64 = 3;

const WORDS: usize = 6;

/// The shared memory's layout; all zero is a new one.
#[derive(Debug, Default)]
#[repr(C)]
pub struct Slots {
    /// The adapter the window draws on, its LUID's high part above its low;
    /// 0 while unsaid.
    adapter: AtomicU64,
    /// The last picture's number.
    pictures: AtomicU64,
    /// The last texture's number: a texture's name is never used again,
    /// since the window may still hold the old one open under it.
    textures: AtomicU32,
    states: [AtomicU64; SLOTS],
    described: [[AtomicU32; WORDS]; SLOTS],
}

/// What a slot's picture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Described {
    /// Which texture holds it: see [`Slots::new_texture`].
    pub texture: u32,
    pub width: u32,
    pub height: u32,
    /// P010 rather than NV12.
    pub ten_bit: bool,
    pub color: Color,
    pub orientation: Orientation,
}

/// A picture the window took: its slot is its own until [`Slots::release`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    pub slot: usize,
    pub picture: u64,
    pub described: Described,
}

impl Slots {
    pub fn set_adapter(&self, (high, low): (i32, u32)) {
        let luid = u64::from(high as u32) << 32 | u64::from(low);
        self.adapter.store(luid, Ordering::Release);
    }

    pub fn adapter(&self) -> Option<(i32, u32)> {
        let luid = self.adapter.load(Ordering::Acquire);
        (luid != 0).then_some(((luid >> 32) as i32, luid as u32))
    }

    /// A number for a new texture.
    pub fn new_texture(&self) -> u32 {
        self.textures
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1)
    }

    /// A slot for the worker to write: a free one, or else the oldest the
    /// window hasn't taken, whose picture is dropped. None while the window
    /// holds them all.
    pub fn claim(&self) -> Option<usize> {
        loop {
            let states = self.load();
            let slot = states
                .iter()
                .position(|state| state & KIND == FREE)
                .or_else(|| {
                    published(&states)
                        .min_by_key(|&(_, picture)| picture)
                        .map(|(slot, _)| slot)
                })?;
            // The window may have taken it meanwhile: look again.
            if self.turn(slot, states[slot], WRITING) {
                return Some(slot);
            }
        }
    }

    /// Hands the window the picture written in `slot`, which was claimed.
    pub fn publish(&self, slot: usize, described: &Described) {
        let picture = self.pictures.fetch_add(1, Ordering::Relaxed) + 1;
        for (word, value) in self.described[slot].iter().zip(encode(described)) {
            word.store(value, Ordering::Relaxed);
        }
        self.states[slot].store(picture << 2 | PUBLISHED, Ordering::Release);
    }

    /// Frees a claimed slot nothing was written in.
    pub fn abandon(&self, slot: usize) {
        self.states[slot].store(FREE, Ordering::Release);
    }

    /// The newest picture handed over, if one is waiting; older ones are
    /// freed unread.
    pub fn take(&self) -> Option<Taken> {
        loop {
            let states = self.load();
            let (slot, picture) = published(&states).max_by_key(|&(_, picture)| picture)?;
            // The worker may be writing over it: look again.
            if !self.turn(slot, states[slot], picture << 2 | TAKEN) {
                continue;
            }
            // Look again before freeing older ones: the first look reads the
            // slots one by one, and can miss one handed over just before this
            // one, which must not come after it.
            let states = self.load();
            for (older, number) in published(&states) {
                if number < picture {
                    self.turn(older, states[older], FREE);
                }
            }
            let words = std::array::from_fn(|at| self.described[slot][at].load(Ordering::Relaxed));
            match decode(words) {
                Some(described) => {
                    return Some(Taken {
                        slot,
                        picture,
                        described,
                    });
                }
                None => self.release(slot, picture),
            }
        }
    }

    /// Frees the slot of a picture the window has read, or dropped unread.
    pub fn release(&self, slot: usize, picture: u64) {
        if slot < SLOTS {
            self.turn(slot, picture << 2 | TAKEN, FREE);
        }
    }

    /// Whether a picture handed over waits to be taken.
    pub fn waiting(&self) -> bool {
        published(&self.load()).next().is_some()
    }

    fn load(&self) -> [u64; SLOTS] {
        std::array::from_fn(|slot| self.states[slot].load(Ordering::Acquire))
    }

    fn turn(&self, slot: usize, from: u64, to: u64) -> bool {
        self.states[slot]
            .compare_exchange(from, to, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
}

/// Each published slot and its picture's number.
fn published(states: &[u64; SLOTS]) -> impl Iterator<Item = (usize, u64)> {
    states
        .iter()
        .enumerate()
        .filter(|&(_, state)| state & KIND == PUBLISHED)
        .map(|(slot, state)| (slot, state >> 2))
}

const MATRICES: [Matrix; 4] = [Matrix::Rgb, Matrix::Bt601, Matrix::Bt709, Matrix::Bt2020];
const TRANSFERS: [Transfer; 4] = [Transfer::Srgb, Transfer::Bt709, Transfer::Pq, Transfer::Hlg];

fn encode(described: &Described) -> [u32; WORDS] {
    let color = described.color;
    let at = |found: Option<usize>| found.unwrap_or(0) as u32;
    let colors = at(MATRICES.iter().position(|&m| m == color.matrix))
        | at(TRANSFERS.iter().position(|&t| t == color.transfer)) << 4
        | u32::from(color.gamut == Gamut::Bt2020) << 8
        | u32::from(color.range == Range::Full) << 9
        | u32::from(described.ten_bit) << 10
        | u32::from(described.orientation.flip) << 11
        | u32::from(described.orientation.turns % 4) << 12;
    [
        described.texture,
        described.width,
        described.height,
        colors,
        u32::from(color.peak_nits.unwrap_or(0)),
        0,
    ]
}

/// None for a size no picture has.
fn decode([texture, width, height, colors, peak, _]: [u32; WORDS]) -> Option<Described> {
    let side = |side: u32| (2..=MOST_SIDE).contains(&side) && side.is_multiple_of(2);
    if !side(width) || !side(height) {
        return None;
    }
    let bit = |at: u32| colors >> at & 1 != 0;
    Some(Described {
        texture,
        width,
        height,
        ten_bit: bit(10),
        color: Color {
            matrix: *MATRICES.get((colors & 0xf) as usize)?,
            transfer: *TRANSFERS.get((colors >> 4 & 0xf) as usize)?,
            gamut: if bit(8) { Gamut::Bt2020 } else { Gamut::Bt709 },
            range: if bit(9) { Range::Full } else { Range::Limited },
            peak_nits: u16::try_from(peak).ok().filter(|&nits| nits > 0),
        },
        orientation: Orientation {
            turns: (colors >> 12 & 3) as u8,
            flip: bit(11),
        },
    })
}

#[cfg(test)]
mod tests;
