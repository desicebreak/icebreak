//! State the window keeps between frames for `view/arrange`.

/// A drag going on.
pub struct Arranging {
    pub dragged: usize,
    /// Which places the dragged one may drop on, by place.
    pub droppable: Vec<bool>,
    /// The place the pointer is over.
    pub over: Option<usize>,
    /// Where the pointer lifted it.
    pub lifted: Option<[f32; 2]>,
}
