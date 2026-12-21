//! X11 capture against an Xvfb of its own. Passes without testing where
//! there's no Xvfb.

use std::sync::Arc;

use super::{
    test_server::{COLOUR, Xvfb, show_window},
    *,
};

fn pixel(picture: &X11Picture, x: u32, y: u32) -> u32 {
    let at = (y * picture.stride + x * 4) as usize;
    let bytes = picture.bytes.as_ref().as_ref();
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) & 0xff_ffff
}

#[test]
fn captures_a_screen_and_a_window() {
    let Some(xvfb) = Xvfb::start() else {
        eprintln!("no Xvfb: X11 capture not tested");
        return;
    };
    let display = Some(xvfb.display.as_str());
    let (_shown, window) = show_window(&xvfb.display, "Grüße");

    assert_eq!(
        windows(display).unwrap(),
        [(u64::from(window), "Grüße".to_owned())]
    );
    let screens = screens(display).unwrap();
    assert_eq!(screens.len(), 1);
    assert_eq!((screens[0].width, screens[0].height), (320, 240));

    let mut screen = X11Capture::open(display, Target::Screen(screens[0].id), false).unwrap();
    let first = screen.take().unwrap().expect("a picture of the screen");
    assert_eq!((first.width, first.height, first.stride), (320, 240, 1280));
    assert_eq!(pixel(&first, 110, 90), COLOUR);
    assert_eq!(pixel(&first, 5, 5), 0, "-br's black");
    // The picture held keeps its memory; the next is written elsewhere.
    let second = screen.take().unwrap().unwrap();
    assert!(!Arc::ptr_eq(&first.bytes, &second.bytes));
    drop(first);
    let third = screen.take().unwrap().unwrap();
    assert!(!Arc::ptr_eq(&second.bytes, &third.bytes), "the one let go");

    let mut shown = X11Capture::open(display, Target::Window(window.into()), false).unwrap();
    let picture = shown.take().unwrap().expect("a picture of the window");
    assert_eq!((picture.width, picture.height), (64, 48));
    assert_eq!(pixel(&picture, 0, 0), COLOUR);
    assert_eq!(pixel(&picture, 63, 47), COLOUR);

    // Xvfb's pointer starts in the middle, over black, and its cursor has
    // white in it.
    let mut pointed = X11Capture::open(display, Target::Screen(screens[0].id), true).unwrap();
    let picture = pointed.take().unwrap().unwrap();
    let lit = (104..136)
        .flat_map(|y| (144..176).map(move |x| (x, y)))
        .any(|(x, y)| pixel(&picture, x, y) != 0);
    assert!(lit, "the cursor shows");
}
