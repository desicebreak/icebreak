//! The pictures an installed theme package puts on the window's surfaces
//! (`theme.json`'s `art.surfaces`): each is decoded once, when the theme or
//! its options change, and drawn under the content of its pane, over the
//! pane's ground, with the fit, opacity and dimming the theme gave
//! (docs/client/rune.md, "Theme packages").
//!
//! Only pictures in the theme's folder are drawn here: its textures, tiles,
//! blurs, sprite sheets, drift, overlays, glass, text looks, particles,
//! events and keys are not (docs/client/rune-parity.md).

use std::{collections::BTreeMap, sync::Arc};

use icebreak_core::{
    chat::Picture,
    themes::{
        install::Themes,
        options::{self, Choices},
        package::{
            Mode,
            art::{ArtSurface, Fit, Source},
        },
    },
};
use rune::{Color, El, SurfaceFit, el, row};

use crate::{pictures::image_fit, window::Window};

/// The most a picture is kept at across or down: a pane is never larger
/// than the window, and a larger picture would be cut down to it anyway.
const MOST: u32 = 1600;

/// One picture of a surface, as its theme placed it.
struct Placed {
    picture: Picture,
    fit: SurfaceFit,
    /// Where it sits when it has a size of its own, 0 to 1 across and down.
    position: (f32, f32),
    opacity: f32,
    /// Darkens it: 0 none, 1 black.
    dim: f32,
    /// Logical pixels drawn at, instead of over the whole surface.
    size: Option<(f32, f32)>,
}

/// What the applied theme puts on each surface.
#[derive(Default)]
pub(crate) struct Art {
    surfaces: BTreeMap<ArtSurface, Vec<Placed>>,
}

/// The art kept for the applied theme, and what it was read for.
#[derive(Default)]
pub(crate) struct Held {
    made_for: Option<(Option<String>, String)>,
    read_at: Option<u64>,
    art: Arc<Art>,
}

impl Held {
    /// The surfaces that have art, for the tests.
    #[cfg(test)]
    pub(crate) fn surfaces(&self) -> Vec<ArtSurface> {
        self.art.surfaces.keys().copied().collect()
    }
}

fn mode(choices: &Choices) -> Mode {
    match choices.get(options::MODE).and_then(|value| value.as_str()) {
        Some("light") => Mode::Light,
        _ => Mode::Dark,
    }
}

/// The pictures of installed theme `id`, with its options `choices`.
fn read(root: &std::path::Path, id: &str, choices: &Choices) -> Art {
    let (installed, _) = Themes::open(root).installed_and_refused();
    let Some(theme) = installed.into_iter().find(|theme| theme.id == id) else {
        return Art::default();
    };
    let package = &theme.package;
    let Ok(resolved) = package.resolve_with(package.mode_for(mode(choices)), choices) else {
        return Art::default();
    };
    let mut art = Art::default();
    for (surface, layers) in &resolved.art.surfaces {
        for layer in layers {
            let Source::Image(path) = &layer.source else {
                continue;
            };
            // A tile has no stand-in in Rune's image fits.
            let fit = match layer.fit {
                Fit::Cover => SurfaceFit::Fill,
                Fit::Contain => SurfaceFit::Fit,
                Fit::Stretch => SurfaceFit::Stretch,
                Fit::Tile => continue,
            };
            let file = theme.folder.join(path);
            let Some(picture) = icebreak_core::chat::decode_picture_at(&file, MOST, MOST) else {
                tracing::warn!(theme = id, file = %file.display(), "a theme's picture couldn't be read");
                continue;
            };
            art.surfaces.entry(*surface).or_default().push(Placed {
                picture,
                fit,
                position: layer.position,
                opacity: layer.opacity.clamp(0.0, 1.0),
                dim: layer.dim.clamp(0.0, 1.0),
                size: layer.size,
            });
        }
    }
    art
}

impl Window {
    /// Reads the applied theme's pictures again when the theme or its
    /// options changed; true then.
    pub(crate) fn sync_art(&mut self) -> bool {
        let revision = self.prefs.revision();
        if self.art.read_at == Some(revision) {
            return false;
        }
        self.art.read_at = Some(revision);
        let id = self.prefs.theme.clone();
        let choices: Choices = id
            .as_deref()
            .and_then(|id| {
                self.prefs
                    .get::<BTreeMap<String, Choices>>("theme_options")?
                    .remove(id)
            })
            .unwrap_or_default();
        let key = (id.clone(), format!("{choices:?}"));
        if self.art.made_for.as_ref() == Some(&key) {
            return false;
        }
        let art = id
            .as_deref()
            .map_or_else(Art::default, |id| read(self.client.root(), id, &choices));
        self.art.made_for = Some(key);
        let changed = !art.surfaces.is_empty() || !self.art.art.surfaces.is_empty();
        self.art.art = Arc::new(art);
        changed
    }

    /// The pictures of `surface`, to be the first child of its pane: they
    /// fill it, over its own ground and under the rest of its content.
    pub(crate) fn art_under(&self, surface: ArtSurface) -> Option<El> {
        let layers = self.art.art.surfaces.get(&surface)?;
        let mut stack = el()
            .key(format!("art/{}", surface.name()))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .clip_x();
        for placed in layers {
            let Some(picture) = image_fit(&placed.picture, placed.fit) else {
                continue;
            };
            let picture = match placed.size {
                Some((width, height)) => picture.size(width, height),
                None => picture.w_full().h_full(),
            };
            let mut layer = row()
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .opacity(placed.opacity);
            if placed.size.is_some() {
                // Where a picture of its own size sits: the nearest of the
                // start, the middle and the end.
                layer = match placed.position.0 {
                    x if x < 0.25 => layer,
                    x if x > 0.75 => layer.justify_end(),
                    _ => layer.justify_center(),
                };
                layer = match placed.position.1 {
                    y if y < 0.25 => layer,
                    y if y > 0.75 => layer.items_end(),
                    _ => layer.items_center(),
                };
            }
            layer = layer.child(picture);
            if placed.dim > 0.0 {
                layer = layer.child(
                    el().absolute(0.0, 0.0)
                        .w_full()
                        .h_full()
                        .fill(Color::srgb(0).alpha(placed.dim)),
                );
            }
            stack = stack.child(layer);
        }
        Some(stack)
    }
}
