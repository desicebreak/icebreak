//! A profile's banner, and the colour in its place where there's none.

use icebreak_media::dominant_colour::{Order, dominant};
use icebreak_model::chat::{Picture, PixelBuffer};
use rune::{Color, El, SurfaceFit};

use crate::{
    look::rgb,
    pictures::{Shared, image_fit},
    window::Window,
};

/// The colour that stands out most in `picture`, worked out once.
fn tone(picture: &Picture) -> Option<u32> {
    let shared = picture.rgba.buffer::<Shared>()?;
    *shared
        .tone
        .get_or_init(|| dominant(shared.bytes(), Order::Rgba))
}

impl Window {
    pub fn banner(&self, address: Option<&str>, height: f32) -> Option<El> {
        let picture = self.client.state().pictures.get(address?)?;
        Some(image_fit(picture, SurfaceFit::Fill)?.w_full().h(height))
    }

    /// What a banner without a picture is filled with, in Discord's order:
    /// the profile theme's first colour, its accent, then the colour that
    /// stands out most in the avatar.
    pub fn banner_ground(
        &self,
        theme: Option<[u32; 2]>,
        accent: Option<u32>,
        avatar: Option<&str>,
    ) -> Color {
        theme
            .map(|[first, _]| first)
            .or(accent)
            .or_else(|| tone(self.client.state().pictures.get(avatar?)?))
            .map_or(self.look.active, rgb)
    }
}
