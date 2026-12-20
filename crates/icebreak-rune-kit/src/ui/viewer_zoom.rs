//! State the window keeps between frames for `view/viewer_zoom`.

/// The zoom of the picture shown, for the message and place it was made for.
#[derive(Default)]
pub struct ViewerZoom {
    pub picture: Option<(String, usize)>,
    pub zoomed: bool,
    /// How far the zoomed picture's middle is from the room's.
    pub offset: [f32; 2],
    /// Where the drag in progress had reached.
    pub last: [f32; 2],
    /// The size of the room, as layout last put it.
    pub room: [f32; 2],
}

impl ViewerZoom {
    /// What the picture at `place` is drawn at: unzoomed unless this zoom is
    /// for it.
    pub fn drawn(&self, item: &str, index: usize) -> Drawn {
        if self.is_for(item, index) {
            Drawn {
                zoomed: self.zoomed,
                offset: self.offset,
            }
        } else {
            Drawn {
                zoomed: false,
                offset: [0.0; 2],
            }
        }
    }

    pub fn is_for(&self, item: &str, index: usize) -> bool {
        self.picture
            .as_ref()
            .is_some_and(|(held, at)| held == item && *at == index)
    }

    /// Makes this the zoom of the picture at `place`, fitted when it was
    /// another's.
    pub fn take(&mut self, item: &str, index: usize) {
        if !self.is_for(item, index) {
            *self = Self {
                picture: Some((item.to_owned(), index)),
                ..Self::default()
            };
        }
    }
}

/// What a picture is drawn at.
#[derive(Clone, Copy)]
pub struct Drawn {
    pub zoomed: bool,
    pub offset: [f32; 2],
}
