//! Where the GIFs go: each as tall as its own shape makes it, in the shortest
//! of the picker's columns, as Discord's do. The list is cut into bands of one
//! height, each holding the tiles that start in it, so that it's built and
//! scrolled as a list of rows.

use super::width::tiles;

/// A column at the least, and the room between tiles.
const COLUMN: f32 = 180.0;
pub(super) const GUTTER: f32 = 12.0;
/// How tall a band is.
pub(super) const BAND: f32 = 100.0;
/// The tallest a tile gets for its width: a taller GIF is cropped, as a tile
/// has to be shorter than what Rune keeps built above the view.
const TALLEST: f32 = 2.0;
const FLATTEST: f32 = 0.2;

/// Where a tile is, from the left and top of the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Default)]
pub(super) struct Masonry {
    pub places: Vec<Place>,
    /// The tiles that start in each band.
    pub bands: Vec<Vec<usize>>,
}

/// How many columns go in `room`, and how wide each is.
pub(super) fn columns(room: f32) -> (usize, f32) {
    tiles(room, COLUMN, GUTTER)
}

/// How many times as tall as wide a picture is; a square's when its size
/// isn't known.
fn shape((width, height): (u32, u32)) -> f32 {
    if width == 0 || height == 0 {
        1.0
    } else {
        height as f32 / width as f32
    }
}

/// The size in pixels to decode a picture of `size` at, to fill a tile
/// `width` wide.
pub(super) fn pixels(size: (u32, u32), width: f32) -> (u32, u32) {
    let side = |side: f32| icebreak_model::density::pixels(side.ceil() as u32);
    if size.0 == 0 || size.1 == 0 {
        // As wide as the tile, however tall it turns out.
        return (side(width), side(width * TALLEST));
    }
    let shape = shape(size).max(FLATTEST);
    // One flatter than its tile fills it by its height.
    let width = width * (shape / self::shape(size));
    (side(width), side(width * self::shape(size)))
}

impl Masonry {
    /// Of pictures of these sizes, in a list `room` wide.
    pub fn new(room: f32, sizes: impl Iterator<Item = (u32, u32)>) -> Self {
        let (count, width) = columns(room);
        let mut ends = vec![0.0_f32; count];
        let mut masonry = Self::default();
        for (index, size) in sizes.enumerate() {
            let height = (width * shape(size).clamp(FLATTEST, TALLEST)).round();
            let mut shortest = 0;
            for column in 1..count {
                if ends[column] < ends[shortest] {
                    shortest = column;
                }
            }
            let y = ends[shortest];
            ends[shortest] = y + height + GUTTER;
            masonry.places.push(Place {
                x: shortest as f32 * (width + GUTTER),
                y,
                width,
                height,
            });
            let band = (y / BAND) as usize;
            if masonry.bands.len() <= band {
                masonry.bands.resize_with(band + 1, Vec::new);
            }
            masonry.bands[band].push(index);
        }
        let end = ends.into_iter().fold(0.0, f32::max);
        masonry
            .bands
            .resize_with((end / BAND).ceil() as usize, Vec::new);
        masonry
    }

    /// The tiles any of which is between `from` and `to`, down the list.
    pub fn between(&self, from: f32, to: f32) -> impl Iterator<Item = usize> {
        // The tallest of them starts this far above.
        let tallest = self
            .places
            .first()
            .map_or(0.0, |place| place.width * TALLEST);
        let band = |y: f32| ((y.max(0.0) / BAND) as usize).min(self.bands.len());
        let bands = band(from - tallest)..(band(to) + 1).min(self.bands.len());
        self.bands[bands]
            .iter()
            .flatten()
            .copied()
            .filter(move |&index| {
                let place = self.places[index];
                place.y < to && place.y + place.height > from
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gif_keeps_its_shape_and_goes_in_the_shortest_column() {
        let sizes = [(200, 100), (100, 150), (400, 400), (0, 0)];
        let masonry = Masonry::new(472.0, sizes.into_iter());
        let at: Vec<_> = masonry
            .places
            .iter()
            .map(|place| (place.x, place.y, place.width, place.height))
            .collect();
        assert_eq!(
            at,
            [
                (0.0, 0.0, 230.0, 115.0),
                (242.0, 0.0, 230.0, 345.0),
                (0.0, 127.0, 230.0, 230.0),
                (242.0, 357.0, 230.0, 230.0),
            ]
        );
        // To the end of the longest column, 599 with its gutter.
        assert_eq!(
            masonry.bands,
            [vec![0, 1], vec![2], vec![], vec![3], vec![], vec![]]
        );
        // The second reaches into the bands under the one it starts in.
        assert_eq!(masonry.between(200.0, 400.0).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(masonry.between(-50.0, 115.0).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(masonry.between(900.0, 1000.0).count(), 0);
    }

    #[test]
    fn a_picture_is_decoded_to_fill_its_tile() {
        assert_eq!(pixels((400, 300), 230.0), (230, 173));
        // Cropped to its tile: a tall one at the top and bottom, a flat one at
        // the sides.
        assert_eq!(pixels((100, 400), 230.0), (230, 920));
        assert_eq!(pixels((1000, 100), 230.0), (460, 46));
        assert_eq!(pixels((0, 0), 230.0), (230, 460));
    }
}
