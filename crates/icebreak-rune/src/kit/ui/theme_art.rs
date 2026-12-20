//! State the window keeps between frames for `theme_art`.

use icebreak_core::chat::Picture;
use icebreak_core::themes::package::art::ArtSurface;
use rune::SurfaceFit;
use std::collections::BTreeMap;
use std::sync::Arc;

/// One picture of a surface, as its theme placed it.
pub struct Placed {
    pub picture: Picture,
    pub fit: SurfaceFit,
    /// Where it sits when it has a size of its own, 0 to 1 across and down.
    pub position: (f32, f32),
    pub opacity: f32,
    /// Darkens it: 0 none, 1 black.
    pub dim: f32,
    /// Logical pixels drawn at, instead of over the whole surface.
    pub size: Option<(f32, f32)>,
}

/// What the applied theme puts on each surface.
#[derive(Default)]
pub struct Art {
    pub surfaces: BTreeMap<ArtSurface, Vec<Placed>>,
}

/// The art kept for the applied theme, and what it was read for.
#[derive(Default)]
pub struct Held {
    pub made_for: Option<(Option<String>, String)>,
    pub read_at: Option<u64>,
    pub art: Arc<Art>,
}

impl Held {
    /// The surfaces that have art, for the tests.
    #[cfg(test)]
    pub fn surfaces(&self) -> Vec<ArtSurface> {
        self.art.surfaces.keys().copied().collect()
    }
}
