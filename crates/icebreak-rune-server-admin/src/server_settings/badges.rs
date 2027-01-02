//! The badges Server Tag offers, as it draws them before Discord has made
//! their picture. Discord's ten own badges have no picture on its CDN until a
//! server saves one, so they're Icebreak's own drawings here, in the two
//! colours chosen; a pack's are cut out of the pack's picture from the CDN.

use std::{cell::RefCell, collections::HashMap};

use icebreak_app_state::Badge;
use icebreak_rune_kit::{pictures::still, window::Window};
use rune::{El, ImageFilter, Pixels, SurfaceFit, el};

const SIDE: usize = 16;
/// A pack's picture, and a badge in it: where each place is.
const PACK: (f32, f32) = (600.0, 440.0);
const PACKED: f32 = 128.0;
const PLACES: [(f32, f32); 5] = [
    (60.0, 78.0),
    (236.0, 78.0),
    (412.0, 78.0),
    (146.0, 240.0),
    (322.0, 240.0),
];
/// The drawings kept: every badge, and one in every colour, and then some
/// while a custom colour is typed.
const KEPT: usize = 64;

thread_local! {
    static DRAWN: RefCell<HashMap<(u8, u32, u32), Pixels>> = RefCell::new(HashMap::new());
}

/// `badge`, `side` points square, in `colors`; none while its pack's picture
/// isn't here.
pub(super) fn draw(
    w: &Window,
    packs: &[String; 4],
    badge: &Badge,
    colors: (u32, u32),
    side: f32,
) -> Option<El> {
    let Some((pack, place)) = badge.pack else {
        let pixels = drawn(badge.kind, colors)?;
        return Some(
            el().size(side, side)
                .pixels(&pixels)
                .image_filter(ImageFilter::Nearest),
        );
    };
    let picture = w.client.state().pictures.get(&packs[pack])?;
    let scale = side / PACKED;
    let (x, y) = PLACES[place];
    Some(
        el().size(side, side).clip_rounded(0.0).child(
            still(picture, SurfaceFit::Fill)?
                .size(PACK.0 * scale, PACK.1 * scale)
                .absolute(-x * scale, -y * scale),
        ),
    )
}

fn drawn(kind: u8, (primary, secondary): (u32, u32)) -> Option<Pixels> {
    let art = ART.get(usize::from(kind))?;
    DRAWN.with(|drawn| {
        let mut drawn = drawn.borrow_mut();
        if drawn.len() >= KEPT {
            drawn.clear();
        }
        let pixels = drawn
            .entry((kind, primary, secondary))
            .or_insert_with(|| Pixels::from_rgba(16, 16, paint(art, primary, secondary)));
        Some(pixels.clone())
    })
}

fn paint(art: &[&str; SIDE], primary: u32, secondary: u32) -> Vec<u8> {
    let bytes = |color: u32| {
        let [_, r, g, b] = color.to_be_bytes();
        [r, g, b, 255]
    };
    let light = bytes(secondary).map(|part| part + ((255 - part) as f32 * 0.65) as u8);
    art.iter()
        .flat_map(|line| line.bytes())
        .flat_map(|pixel| match pixel {
            b'#' => [0, 0, 0, 255],
            b'p' => bytes(secondary),
            b's' => bytes(primary),
            b'w' => light,
            _ => [0; 4],
        })
        .collect()
}

/// By Discord's badge type: an outline (`#`), the secondary colour, which is
/// the lighter (`p`), a light of it (`w`), and the primary in its shade (`s`).
#[rustfmt::skip]
const ART: [[&str; SIDE]; 10] = [
    // Sword
    [
        ".............###",
        "............#wp#",
        "...........#wpp#",
        "..........#wpp#.",
        ".........#wpp#..",
        "........#wpp#...",
        ".......#wpp#....",
        "..##..#wpp#.....",
        "..#s##wpp#......",
        "...#sspp#.......",
        "....#ss#........",
        "...#s#ss#.......",
        "..#s#.#s#.......",
        ".#s#...##.......",
        "#ss#............",
        "###.............",
    ],
    // Water drop
    [
        "................",
        ".......##.......",
        "......#pp#......",
        "......#pp#......",
        ".....#pppp#.....",
        "....#pppppp#....",
        "....#pppppp#....",
        "...#pppppppp#...",
        "..#pwppppppps#..",
        "..#pwppppppps#..",
        "..#pwwpppppss#..",
        "..#ppwppppsss#..",
        "...#ppppssss#...",
        "....#ssssss#....",
        ".....######.....",
        "................",
    ],
    // Skull
    [
        "................",
        "....########....",
        "...#wwpppppp#...",
        "..#wwpppppppp#..",
        ".#wwpppppppppp#.",
        ".#wppppppppppp#.",
        ".#p###pppp###p#.",
        ".#p###pppp###s#.",
        ".#p###pppp###s#.",
        ".#pppp#pp#ppss#.",
        "..#ppp####pss#..",
        "...##pppppp##...",
        "....#p#pp#s#....",
        "....#p#pp#s#....",
        ".....######.....",
        "................",
    ],
    // Toadstool
    [
        "................",
        ".....######.....",
        "...##pppppp##...",
        "..#pwwpppppww#..",
        ".#ppwwppwwpwpp#.",
        ".#pppppwwwwppp#.",
        "#wwpppppwwppppw#",
        "#wwppppppppppww#",
        "#ppppppppppppps#",
        ".##############.",
        "....#wwssss#....",
        "....#wwssss#....",
        "....#wwssss#....",
        "....#wwwsss#....",
        ".....######.....",
        "................",
    ],
    // Moon
    [
        "................",
        "....##..........",
        "...#p#..........",
        "..#pp#......##..",
        "..#pp#......#p#.",
        ".#wpp#......#p#.",
        ".#wpp##....##p#.",
        ".#wppp#....#pp#.",
        ".#wpppp####pps#.",
        ".#wwpppppppsss#.",
        "..#wpppppppss#..",
        "..#pppppppsss#..",
        "...#ppppssss#...",
        "....##ssss##....",
        "......####......",
        "................",
    ],
    // Lightning
    [
        "..........####..",
        "........##pp#...",
        "......##ppp#....",
        "....##wppp#.....",
        "..##wppps#......",
        ".#wpppps#.......",
        "#wpppps######...",
        "#pppppppppps#...",
        ".######wpps#....",
        "......#wpps#....",
        ".....#wpps#.....",
        "....#wpps#......",
        "...#pps##.......",
        "..#ps##.........",
        ".###............",
        "................",
    ],
    // Leaf
    [
        "................",
        "..........#####.",
        ".......###pppp#.",
        ".....##pppppsp#.",
        "....#pwwpppsp#..",
        "...#pwwpppspp#..",
        "..#ppwpppsppp#..",
        "..#pppppsppps#..",
        "..#ppppspppps#..",
        "..#pppspppps#...",
        "...##spppss#....",
        "...#s#ssss#.....",
        "..#s#.####......",
        ".#s#............",
        ".##.............",
        "................",
    ],
    // Heart
    [
        "................",
        "................",
        "..####....####..",
        ".#pppp#..#pppp#.",
        "#pwwppp##ppppps#",
        "#pwwpppppppppps#",
        "#pwppppppppppps#",
        "#pppppppppppsss#",
        ".#pppppppppsss#.",
        "..#pppppppsss#..",
        "...#pppppsss#...",
        "....#pppsss#....",
        ".....#psss#.....",
        "......#ss#......",
        ".......##.......",
        "................",
    ],
    // Fire
    [
        "................",
        ".......#........",
        "......#s#.......",
        "......#ss#......",
        ".....#sps#......",
        "....#sppp#.##...",
        "...#sppppp#s#...",
        "..#spppppppps#..",
        "..#sppppppppp#..",
        ".#spppppwppps#..",
        ".#sppppwwwpps#..",
        ".#sppppwwwpps#..",
        ".#sspppwwwpps#..",
        "..#ssppppppss#..",
        "...##ssssss##...",
        ".....######.....",
    ],
    // Compass
    [
        ".......##.......",
        "......#ps#......",
        "......#ps#......",
        ".....#ppss#.....",
        ".....#ppss#.....",
        "..####ppss####..",
        ".#ppppwwwwssss#.",
        "#pppppw##wsssss#",
        "#sssssw##wppppp#",
        ".#sssswwwwpppp#.",
        "..####sspp####..",
        ".....#sspp#.....",
        ".....#sspp#.....",
        "......#sp#......",
        "......#sp#......",
        ".......##.......",
    ],
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_badge_without_a_pack_has_a_square_drawing() {
        for badge in icebreak_app_state::BADGES {
            let art = ART.get(usize::from(badge.kind));
            assert_eq!(art.is_some(), badge.pack.is_none(), "{}", badge.name);
        }
        for (kind, art) in ART.iter().enumerate() {
            for (at, line) in art.iter().enumerate() {
                assert_eq!(line.len(), SIDE, "badge {kind}, line {at}");
            }
            assert_eq!(paint(art, 0xff0000, 0x800000).len(), SIDE * SIDE * 4);
        }
    }
}
