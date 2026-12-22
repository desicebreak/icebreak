//! The window's end: it makes the shared memory, and takes the newest
//! picture from it.

use std::sync::Arc;

use anyhow::Result;

use super::{mapping::Mapping, texture_name};
use crate::{frame::Hold, slots::Described};

#[derive(Debug)]
pub struct Receiver {
    mapping: Arc<Mapping>,
}

/// A picture in a shared texture the worker finished writing.
#[derive(Debug)]
pub struct SharedPicture {
    /// The name the texture is shared under.
    pub texture: String,
    pub described: Described,
    /// Dropping it gives the texture back to the worker: keep it until the
    /// window has read it.
    pub hold: Hold,
}

impl Receiver {
    pub fn new() -> Result<Self> {
        Ok(Self {
            mapping: Arc::new(Mapping::create()?),
        })
    }

    /// What the worker opens the memory by.
    pub fn name(&self) -> &str {
        self.mapping.name()
    }

    /// Says which adapter the window draws on, for the worker to decode on.
    pub fn set_adapter(&self, luid: (i32, u32)) {
        self.mapping.slots().set_adapter(luid);
    }

    /// The newest picture, if one arrived since the last call.
    pub fn take(&self) -> Option<SharedPicture> {
        let taken = self.mapping.slots().take()?;
        let mapping = self.mapping.clone();
        Some(SharedPicture {
            texture: texture_name(self.mapping.name(), taken.described.texture),
            described: taken.described,
            hold: Hold::new(move || mapping.slots().release(taken.slot, taken.picture)),
        })
    }
}
