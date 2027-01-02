//! State the window keeps between frames for `view/viewer_zoom`.

use rune::Live;

/// The zoom of the picture shown, for the message and place it was made for.
pub struct ViewerZoom {
    pub picture: Option<(String, usize)>,
    /// How many times its fitted size the picture is drawn at: 1 as it fits.
    pub scale: f32,
    /// How far the zoomed picture's middle is from the room's.
    pub offset: [f32; 2],
    /// Where the drag in progress had reached.
    pub last: [f32; 2],
    /// The size of the room, as layout last put it.
    pub room: [f32; 2],
    /// How far a finger has pulled the picture toward its neighbour.
    pub slide: Live<[f32; 2]>,
    /// The drag in progress is such a pull.
    pub sliding: bool,
    /// The wait for the image shown, while it's on its way.
    pub loading: Option<Loading>,
    /// The copy button pressed last, of which opening and image.
    pub copied: Option<(u64, usize, &'static str)>,
}

/// The wait for an image the viewer opened on.
#[derive(Clone, Copy)]
pub struct Loading {
    /// The viewer's request and the image's place in its message.
    pub image: (u64, usize),
    /// When the viewer says that it's loading, and whether it does.
    pub due: f64,
    pub long: bool,
}

impl Default for ViewerZoom {
    fn default() -> Self {
        Self {
            picture: None,
            scale: 1.0,
            offset: [0.0; 2],
            last: [0.0; 2],
            room: [0.0; 2],
            slide: Live::new([0.0, 0.0]),
            sliding: false,
            loading: None,
            copied: None,
        }
    }
}

impl ViewerZoom {
    /// What the picture at `place` is drawn at: fitted unless this zoom is
    /// for it.
    pub fn drawn(&self, item: &str, index: usize) -> Drawn {
        if self.is_for(item, index) {
            Drawn {
                scale: self.scale,
                offset: self.offset,
            }
        } else {
            Drawn {
                scale: 1.0,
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
            self.picture = Some((item.to_owned(), index));
            self.scale = 1.0;
            self.offset = [0.0; 2];
            self.last = [0.0; 2];
            self.sliding = false;
            self.slide.snap([0.0, 0.0]);
        }
    }

    pub fn zoomed(&self) -> bool {
        self.scale > 1.0
    }
}

/// What a picture is drawn at.
#[derive(Clone, Copy)]
pub struct Drawn {
    pub scale: f32,
    pub offset: [f32; 2],
}

impl Drawn {
    pub fn zoomed(self) -> bool {
        self.scale > 1.0
    }
}
