//! State the window keeps between frames for the profile card.

use rune::TextEdit;

/// Where a card stands: beside `rect`, on its left or its right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub rect: [f32; 4],
    pub left: bool,
}

/// What the card a click on someone opens keeps between frames.
#[derive(Default)]
pub struct CardUi {
    /// Where the window was pressed last, which is where a card opens; none
    /// once a key was, so one opened from the keyboard stands in the middle.
    pub pressed: Option<(f32, f32)>,
    /// The channel list's and the member list's bounds: a card opened from
    /// either stands beside it, not over it.
    pub sidebar: Option<[f32; 4]>,
    pub members: Option<[f32; 4]>,
    /// Where the open card stands; none while there's no card.
    pub at: Option<Place>,
    /// When a card whose profile is still on its way shows all the same.
    pub due: f64,
    pub shown: bool,
    /// Its "Message @name" box.
    pub message: TextEdit,
}

/// How much of a row counts as pressed around the point: a card opened from a
/// list lines up with the row rather than with the pointer.
const ROW: f32 = 40.0;

impl CardUi {
    /// Where a card opened by the last press goes, in a window `width` by
    /// `height`: beside the list pressed in, otherwise beside the point, on
    /// the side with more room.
    pub fn place(&self, (width, height): (f32, f32)) -> Option<Place> {
        let (x, y) = self.pressed?;
        let inside = |list: &[f32; 4]| {
            (list[0]..list[0] + list[2]).contains(&x) && (list[1]..list[1] + list[3]).contains(&y)
        };
        let list = [self.sidebar, self.members]
            .into_iter()
            .flatten()
            .find(inside);
        let y = (y - ROW / 2.0).clamp(0.0, (height - ROW).max(0.0));
        let (left, wide) = list.map_or((x, 1.0), |list| (list[0], list[2]));
        Some(Place {
            rect: [left, y, wide, ROW],
            left: left + wide / 2.0 > width / 2.0,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(x: f32, y: f32) -> CardUi {
        CardUi {
            pressed: Some((x, y)),
            sidebar: Some([0.0, 32.0, 312.0, 1048.0]),
            members: Some([1656.0, 80.0, 264.0, 1000.0]),
            ..Default::default()
        }
    }

    #[test]
    fn a_card_stands_beside_the_list_it_was_opened_from() {
        let window = (1920.0, 1080.0);
        let place = card(1700.0, 400.0).place(window).unwrap();
        assert_eq!(place.rect, [1656.0, 380.0, 264.0, ROW]);
        assert!(place.left, "over the conversation, not off the window");
        let place = card(100.0, 400.0).place(window).unwrap();
        assert_eq!(place.rect, [0.0, 380.0, 312.0, ROW]);
        assert!(!place.left);
    }

    #[test]
    fn a_card_opened_from_a_message_stands_beside_the_click() {
        let place = card(400.0, 1075.0).place((1920.0, 1080.0)).unwrap();
        assert_eq!(place.rect, [400.0, 1040.0, 1.0, ROW], "inside the window");
        assert!(!place.left);
        assert_eq!(CardUi::default().place((1920.0, 1080.0)), None);
    }
}
