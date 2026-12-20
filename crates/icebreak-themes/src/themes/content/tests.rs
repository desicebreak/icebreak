use super::*;
use crate::themes::package::{Mode, Package};

fn theme(content: &str) -> Result<Package, Error> {
    Package::parse(&format!(
        "theme_api = 1\nid = \"com.example.own\"\nname = \"Own\"\nversion = \"1.0.0\"\n\n[content]\n{content}\n\n[variants.dark]\nbase = \"yap\"\n"
    ))
}

#[test]
fn reads_every_content_field() {
    let package = theme(
        r##"embeds = "theme"
activity = "theme"

[content.media.duotone]
dark = "#03110a"
light = "#5cff85"

[content.avatars]
shape = { rounded = 6 }
decorations = "hide"
ring = { colour = "#5cff85", width = 2 }

[content.names]
colours = "clamp"
colour = "#5cff85"
saturation = [0.2, 0.5]
lightness = [0.6, 0.8]
styles = "theme"
nameplates = "tint"

[content.profiles]
themes = "theme"
effects = "hide"
"##,
    )
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let content = package.resolve(Mode::Dark).unwrap().content;
    assert_eq!(
        content.media,
        Media::Duotone {
            dark: 0xff03110a,
            light: 0xff5cff85
        }
    );
    assert_eq!(content.avatars.shape, AvatarShape::Rounded);
    assert_eq!(content.avatars.radius, 6.0);
    assert_eq!(content.avatars.decorations, Shown::Hide);
    assert_eq!(content.avatars.ring, Some((0xff5cff85, 2.0)));
    assert_eq!(content.names.colours, NameColours::Clamp);
    assert_eq!(content.names.saturation, Some((0.2, 0.5)));
    assert_eq!(content.names.styles, Follow::Theme);
    assert_eq!(content.names.nameplates, Nameplates::Tint);
    assert_eq!(content.profiles.themes, Follow::Theme);
    assert_eq!(content.profiles.effects, Shown::Hide);
    assert_eq!(content.embeds, Follow::Theme);
    assert_eq!(content.activity, Follow::Theme);
    assert!(
        content
            .summary()
            .unwrap()
            .starts_with("content (if allowed): duotone pictures")
    );
}

#[test]
fn short_forms_and_stock() {
    let package = theme("media = \"mono\"\navatars = { shape = \"square\" }").unwrap();
    let content = package.resolve(Mode::Dark).unwrap().content;
    assert_eq!(content.media, Media::Mono);
    assert_eq!(content.avatars.shape, AvatarShape::Square);
    let tint = theme("media = { tint = { colour = \"#ff0000\" } }").unwrap();
    assert!(matches!(
        tint.resolve(Mode::Dark).unwrap().content.media,
        Media::Tint { amount, .. } if amount == 0.35
    ));
    let stock = theme("").unwrap();
    assert!(stock.resolve(Mode::Dark).unwrap().content.is_stock());
}

#[test]
fn refuses_values_out_of_their_lists() {
    assert!(theme("media = \"sepia\"").is_err());
    assert!(theme("avatars = { shape = \"hexagon\" }").is_err());
    assert!(theme("avatars = { shape = { rounded = 99 } }").is_err());
    assert!(theme("names = { lightness = [0.9, 0.1] }").is_err());
    assert!(theme("embeds = \"loud\"").is_err());
    let noted = theme("sparkle = true").unwrap();
    assert!(
        noted
            .notes
            .iter()
            .any(|note| note.contains("content.sparkle"))
    );
}

fn green() -> Dither {
    match theme(
        r##"media = { dither = { palette = ["#B8FFC8", "#020A04", "#2F8A4A"], matrix = 2 } }"##,
    )
    .unwrap()
    .resolve(Mode::Dark)
    .unwrap()
    .content
    .media
    {
        Media::Dither(dither) => dither,
        other => panic!("{other:?}"),
    }
}

#[test]
fn reads_a_dither_palette_dark_to_light() {
    let dither = green();
    assert_eq!(dither.palette(), [0xff020a04, 0xff2f8a4a, 0xffb8ffc8]);
    assert_eq!((dither.matrix, dither.scale), (2, 1));
    let stock = theme(r##"media = { dither = { palette = ["#000000", "#ffffff"] } }"##).unwrap();
    assert!(matches!(
        stock.resolve(Mode::Dark).unwrap().content.media,
        Media::Dither(Dither {
            matrix: 4,
            scale: 1,
            len: 2,
            ..
        })
    ));
    assert!(
        stock
            .resolve(Mode::Dark)
            .unwrap()
            .content
            .summary()
            .unwrap()
            .contains("dither pictures")
    );
    assert!(theme(r##"media = { dither = { palette = ["#000000"] } }"##).is_err());
    assert!(
        theme(r##"media = { dither = { palette = ["#000000", "#ffffff"], matrix = 3 } }"##)
            .is_err()
    );
    assert!(
        theme(r##"media = { dither = { palette = ["#000000", "#ffffff"], scale = 9 } }"##).is_err()
    );
    assert!(
        theme(r##"media = { dither = { palette = ["#000000", "#ffffff"], glow = 1 } }"##).is_err()
    );
}

#[test]
fn dithering_uses_only_the_palette_and_follows_brightness() {
    let dither = green();
    // A flat dark grey, 4 by 4, between the first two colours: a
    // pattern of both.
    let mut grey = [64u8, 64, 64, 200].repeat(16);
    super::dither(&dither, &mut grey, 4);
    let palette: Vec<[u8; 3]> = dither.palette().iter().map(|c| channels(*c)).collect();
    let mut seen = std::collections::BTreeSet::new();
    for pixel in grey.as_chunks::<4>().0 {
        assert!(
            palette.contains(&[pixel[0], pixel[1], pixel[2]]),
            "{pixel:?}"
        );
        assert_eq!(pixel[3], 200);
        seen.insert([pixel[0], pixel[1], pixel[2]]);
    }
    assert_eq!(seen.len(), 2, "a grey between two colours mixes them");
    // Black and white stay the palette's ends.
    let mut ends = [0u8, 0, 0, 255, 255, 255, 255, 255];
    super::dither(&dither, &mut ends, 2);
    assert_eq!(&ends[..3], &channels(dither.palette[0]));
    assert_eq!(&ends[4..7], &channels(dither.palette[2]));
    // The same picture dithers the same each time.
    let mut again = [64u8, 64, 64, 200].repeat(16);
    super::dither(&dither, &mut again, 4);
    assert_eq!(grey, again);
    // Without the pattern, the palette is a gradient.
    let mut smooth = [128u8, 128, 128, 255];
    recolour(Media::Dither(dither), &mut smooth);
    assert_eq!(&smooth[..3], &gradient(dither.palette(), 128));
    assert!(Dither::patterned(400, 300) && !Dither::patterned(48, 48));
    assert_eq!(bayer(2), [0, 2, 3, 1]);
    let four = bayer(4);
    let mut sorted = four;
    sorted.sort_unstable();
    assert_eq!(sorted, (0..16).collect::<Vec<u8>>());
}

#[test]
fn reads_illuminated_initials() {
    let package = theme(
        r##"[content.avatars]
mode = "initial"

[content.avatars.initial]
font = "names"
colour = "#9e263b"
size = 0.9
ground = "#09090b"
border = { colour = "#29252a" }
hover = "initial"
members = true
"##,
    )
    .unwrap();
    assert!(package.notes.is_empty(), "{:?}", package.notes);
    let content = package.resolve(Mode::Dark).unwrap().content;
    let initials = content.avatars.initials.unwrap();
    assert_eq!(initials.font, Role::Names);
    assert_eq!(initials.colour, Some(0xff9e263b));
    assert_eq!(initials.border, Some((0xff29252a, 1.0)));
    assert!(!initials.reveal && initials.members);
    assert!(content.phrase().unwrap().contains("illuminated initials"));
    let plain = theme("avatars = { mode = \"initial\" }").unwrap();
    let initials = plain.resolve(Mode::Dark).unwrap().content.avatars.initials;
    assert_eq!(initials, Some(Initials::default()));
    assert!(theme("avatars = { mode = \"letters\" }").is_err());
    assert!(theme("avatars = { initial = { size = 3 } }").is_err());
    assert!(theme("avatars = { initial = { font = \"fraktur.ttf\" } }").is_err());
    assert_eq!(initial_letter("bob"), Some("B".into()));
    assert_eq!(initial_letter("  élodie"), Some("É".into()));
    assert_eq!(initial_letter("Ωmega"), Some("Ω".into()));
    assert_eq!(initial_letter("😀 sam"), None);
    assert_eq!(initial_letter("山田"), None);
    assert_eq!(initial_letter("_x"), None);
    assert_eq!(initial_letter(""), None);
}

#[test]
fn recolouring_maps_luminance_and_keeps_alpha() {
    let mut pixels = [0, 0, 0, 255, 255, 255, 255, 128];
    recolour(
        Media::Duotone {
            dark: 0xff102030,
            light: 0xffa0b0c0,
        },
        &mut pixels,
    );
    assert_eq!(pixels, [0x10, 0x20, 0x30, 255, 0xa0, 0xb0, 0xc0, 128]);
    let mut grey = [255, 0, 0, 255];
    recolour(Media::Mono, &mut grey);
    assert_eq!(grey[0], grey[1]);
    assert_eq!(grey[1], grey[2]);
    let mut same = [12, 34, 56, 78];
    recolour(Media::Normal, &mut same);
    assert_eq!(same, [12, 34, 56, 78]);
}
