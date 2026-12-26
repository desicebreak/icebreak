//! Desktop icon artwork, imported icons, and pictures drawn from SVG.

use std::{
    io::{Cursor, Read, Write},
    path::Path,
    sync::{Mutex, OnceLock, PoisonError},
};

use icebreak_protocol::desktop::{IconChoice, IconTarget};
use icebreak_themes::theme::{self, Theme};
use image::{ImageFormat, ImageReader, RgbaImage, imageops};

/// A picture as straight (not premultiplied) RGBA, four bytes a pixel.
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

const ICON_SIZE: u32 = 256;
const MAX_ICON_CACHE: usize = 32;
const DEFAULT_ACCENT: u32 = 0xffbf47;
#[cfg(any(target_os = "linux", windows))]
const DEFAULT_ON_ACCENT: u32 = 0x1d1607;
#[cfg(any(target_os = "linux", windows))]
const WINDOW_SVG: &str = include_str!("../assets/icons/app/icon.svg");
const LOGO_SVG: &str = include_str!("../assets/icons/ui/logo.svg");
const BADGE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="78" height="78">
    <circle cx="61" cy="61" r="16" fill="#202126"/>
    <circle cx="61" cy="61" r="12" fill="#f0545e"/>
</svg>"##;

#[derive(Clone, Copy, PartialEq, Eq)]
enum IconCacheKey {
    #[cfg(any(target_os = "linux", windows))]
    Window {
        size: u32,
        accent: u32,
        on_accent: u32,
    },
    Tray {
        size: u32,
        accent: u32,
        unread: bool,
    },
    TrayBadge {
        size: u32,
    },
}

struct CachedRgba {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl CachedRgba {
    fn from_rgba(rgba: &Rgba) -> Self {
        Self {
            width: rgba.width,
            height: rgba.height,
            pixels: rgba.pixels.clone(),
        }
    }

    fn to_rgba(&self) -> Rgba {
        Rgba {
            width: self.width,
            height: self.height,
            pixels: self.pixels.clone(),
        }
    }
}

fn cached_icon(key: IconCacheKey, render: impl FnOnce() -> Option<Rgba>) -> Option<Rgba> {
    static CACHE: OnceLock<Mutex<Vec<(IconCacheKey, CachedRgba)>>> = OnceLock::new();
    let mutex = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    {
        let cache = mutex.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, entry)) = cache.iter().find(|(k, _)| *k == key) {
            return Some(entry.to_rgba());
        }
    }
    let rendered = render()?;
    let mut cache = mutex.lock().unwrap_or_else(PoisonError::into_inner);
    if !cache.iter().any(|(k, _)| *k == key) {
        if cache.len() >= MAX_ICON_CACHE {
            cache.remove(0);
        }
        cache.push((key, CachedRgba::from_rgba(&rendered)));
    }
    Some(rendered)
}

fn parse_tree(svg: &[u8]) -> Option<resvg::usvg::Tree> {
    use resvg::usvg;
    usvg::Tree::from_data(svg, &usvg::Options::default(), &usvg::Resolvers::default()).ok()
}

#[cfg(any(target_os = "linux", windows))]
fn window_tree() -> Option<&'static resvg::usvg::Tree> {
    static TREE: OnceLock<Option<resvg::usvg::Tree>> = OnceLock::new();
    TREE.get_or_init(|| parse_tree(WINDOW_SVG.as_bytes()))
        .as_ref()
}

fn logo_tree() -> Option<&'static resvg::usvg::Tree> {
    static TREE: OnceLock<Option<resvg::usvg::Tree>> = OnceLock::new();
    TREE.get_or_init(|| parse_tree(LOGO_SVG.as_bytes()))
        .as_ref()
}

fn badge_tree() -> Option<&'static resvg::usvg::Tree> {
    static TREE: OnceLock<Option<resvg::usvg::Tree>> = OnceLock::new();
    TREE.get_or_init(|| parse_tree(BADGE_SVG)).as_ref()
}

/// The window's icon at full size, as the PNG Rune's `set_app_icon` takes:
/// Windows' title bar, taskbar and Alt+Tab.
#[cfg(windows)]
pub fn window_png(artwork: &Artwork) -> Option<Vec<u8>> {
    let icon = artwork.window(ICON_SIZE)?;
    let image = RgbaImage::from_raw(icon.width, icon.height, icon.pixels)?;
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

/// The 256-pixel picture in Icebreak's icon file, which is stored as a PNG:
/// the icon Windows shows on its notifications.
#[cfg(any(windows, test))]
pub fn notification_png() -> Option<&'static [u8]> {
    const ICON: &[u8] = include_bytes!("../assets/icons/app/icebreak.ico");
    let count = u16::from_le_bytes(ICON.get(4..6)?.try_into().ok()?);
    (0..usize::from(count)).find_map(|index| {
        let entry = ICON.get(6 + index * 16..)?.get(..16)?;
        // A width of 0 is 256.
        if entry[0] != 0 {
            return None;
        }
        let size = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
        let start = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
        ICON.get(start..start.checked_add(size)?)
    })
}

const MAX_FILE: u64 = 8 * 1024 * 1024;
const MAX_SIDE: u32 = 4096;

fn filename(target: IconTarget) -> &'static str {
    match target {
        IconTarget::Application => "application-icon.png",
        IconTarget::Tray => "tray-icon.png",
    }
}

/// Reads a supported image and fits it on a square canvas.
pub fn prepare(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_FILE + 1).read_to_end(&mut bytes))
        .map_err(|_| "Could not read the chosen image.")?;
    if bytes.len() as u64 > MAX_FILE {
        return Err("Choose an image no larger than 8 MiB.".into());
    }
    let invalid = "Choose a readable PNG, ICO, JPEG or WebP image.";
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| invalid)?;
    if !matches!(
        reader.format(),
        Some(ImageFormat::Png | ImageFormat::Ico | ImageFormat::Jpeg | ImageFormat::WebP)
    ) {
        return Err(invalid.into());
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|err| match err {
        image::ImageError::Limits(_) => "Choose an image up to 4096 × 4096 pixels.",
        _ => invalid,
    })?;
    let mut resized = if (decoded.width(), decoded.height()) == (ICON_SIZE, ICON_SIZE) {
        decoded.into_rgba8()
    } else {
        decoded
            .resize(ICON_SIZE, ICON_SIZE, imageops::FilterType::Lanczos3)
            .into_rgba8()
    };
    if resized.dimensions() != (ICON_SIZE, ICON_SIZE) {
        let mut square = RgbaImage::new(ICON_SIZE, ICON_SIZE);
        imageops::replace(
            &mut square,
            &resized,
            i64::from((ICON_SIZE - resized.width()) / 2),
            i64::from((ICON_SIZE - resized.height()) / 2),
        );
        resized = square;
    }
    let mut png = Cursor::new(Vec::new());
    resized
        .write_to(&mut png, ImageFormat::Png)
        .map_err(|_| "Could not prepare the icon.")?;
    Ok(png.into_inner())
}

/// Replaces the saved copy only once the new file is complete.
pub fn save(root: &Path, target: IconTarget, png: &[u8]) -> Result<(), String> {
    let save = "Could not save the icon in Icebreak’s data folder.";
    std::fs::create_dir_all(root).map_err(|_| save)?;
    let mut file = tempfile::NamedTempFile::new_in(root).map_err(|_| save)?;
    file.write_all(png).map_err(|_| save)?;
    file.persist(root.join(filename(target)))
        .map_err(|_| save)?;
    Ok(())
}

pub enum Artwork {
    Default,
    Theme(&'static Theme),
    Custom(RgbaImage),
}

impl Artwork {
    pub fn load(root: &Path, target: IconTarget, choice: &IconChoice) -> Self {
        match choice {
            IconChoice::Default => Self::Default,
            IconChoice::Theme(id) => {
                theme::find(id).map_or(Self::Default, |preset| Self::Theme(&preset.theme))
            }
            IconChoice::Custom => {
                let path = root.join(filename(target));
                let result = ImageReader::open(path).ok().and_then(|mut reader| {
                    let mut limits = image::Limits::default();
                    limits.max_image_width = Some(ICON_SIZE);
                    limits.max_image_height = Some(ICON_SIZE);
                    reader.limits(limits);
                    reader.decode().ok()
                });
                result.map_or(Self::Default, |image| Self::Custom(image.into_rgba8()))
            }
        }
    }

    #[cfg(any(target_os = "linux", windows))]
    pub fn window(&self, size: u32) -> Option<Rgba> {
        let (accent, on_accent) = match self {
            Self::Default => (DEFAULT_ACCENT, DEFAULT_ON_ACCENT),
            Self::Theme(theme) => (theme.accent.rgb_part(), theme.on_accent.rgb_part()),
            Self::Custom(image) => return Some(rgba(scale(image, size))),
        };
        let key = IconCacheKey::Window {
            size,
            accent,
            on_accent,
        };
        cached_icon(key, || {
            if (accent, on_accent) == (DEFAULT_ACCENT, DEFAULT_ON_ACCENT) {
                return render_tree(window_tree()?, size);
            }
            let svg = WINDOW_SVG
                .replace("#ffbf47", &format!("#{accent:06x}"))
                .replace("#1d1607", &format!("#{on_accent:06x}"));
            rasterize(svg.as_bytes(), size)
        })
    }

    pub fn tray(&self, size: u32, unread: bool) -> Option<Rgba> {
        let accent = match self {
            Self::Default => DEFAULT_ACCENT,
            Self::Theme(theme) => theme.accent.rgb_part(),
            Self::Custom(image) => {
                let mut pixels = scale(image, size);
                if unread {
                    let badge = cached_icon(IconCacheKey::TrayBadge { size }, || {
                        render_tree(badge_tree()?, size)
                    })?;
                    let badge = RgbaImage::from_raw(badge.width, badge.height, badge.pixels)?;
                    imageops::overlay(&mut pixels, &badge, 0, 0);
                }
                return Some(rgba(pixels));
            }
        };
        let key = IconCacheKey::Tray {
            size,
            accent,
            unread,
        };
        cached_icon(key, || {
            if !unread {
                let mut rendered = render_tree(logo_tree()?, size)?;
                let [_, r, g, b] = accent.to_be_bytes();
                for pixel in rendered.pixels.as_chunks_mut::<4>().0 {
                    if pixel[3] > 0 {
                        pixel[0] = r;
                        pixel[1] = g;
                        pixel[2] = b;
                    }
                }
                return Some(rendered);
            }
            let svg = LOGO_SVG
                .replacen(
                    r#"fill="currentColor" mask"#,
                    &format!("fill=\"#{accent:06x}\" mask"),
                    1,
                )
                .replacen("</mask>", r#"<circle cx="74" cy="74" r="21" /></mask>"#, 1)
                .replacen(
                    "</svg>",
                    r##"<circle cx="74" cy="74" r="15" fill="#f0545e" /></svg>"##,
                    1,
                );
            rasterize(svg.as_bytes(), size)
        })
    }
}

fn scale(image: &RgbaImage, size: u32) -> RgbaImage {
    imageops::resize(image, size, size, imageops::FilterType::Lanczos3)
}

fn rgba(image: RgbaImage) -> Rgba {
    let (width, height) = image.dimensions();
    Rgba {
        width,
        height,
        pixels: image.into_raw(),
    }
}

fn render_tree(tree: &resvg::usvg::Tree, size: u32) -> Option<Rgba> {
    use resvg::tiny_skia;
    let view = tree.size();
    let scale = size as f32 / view.width().max(view.height()).max(1.0);
    let width = (view.width() * scale).round().max(1.0) as u32;
    let height = (view.height() * scale).round().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let byte_len = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(4)?;
    let mut pixels = Vec::with_capacity(byte_len);
    for pixel in pixmap.pixels() {
        let pixel = pixel.demultiply();
        pixels.extend_from_slice(&[pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]);
    }
    Some(Rgba {
        width,
        height,
        pixels,
    })
}

/// An SVG drawn `size` pixels across its wider side, with resvg.
pub fn rasterize(svg: &[u8], size: u32) -> Option<Rgba> {
    let tree = parse_tree(svg)?;
    render_tree(&tree, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notification_icon_has_a_png_picture() {
        let png = notification_png().unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_window_icon_is_drawn_square() {
        let icon = Artwork::Default.window(64).unwrap();
        assert_eq!((icon.width, icon.height), (64, 64));
        assert!(
            icon.pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] == 255)
        );
    }

    #[test]
    fn a_custom_icon_is_kept_independently_and_the_tray_badges_it() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        let source = root.join("source.png");
        let green = image::Rgba([40, 180, 60, 255]);
        RgbaImage::from_pixel(64, 32, green).save(&source).unwrap();
        let prepared = prepare(&source).unwrap();
        save(root, IconTarget::Tray, &prepared).unwrap();
        std::fs::remove_file(source).unwrap();

        let artwork = Artwork::load(root, IconTarget::Tray, &IconChoice::Custom);
        let Artwork::Custom(image) = &artwork else {
            panic!("the saved tray icon should survive removal of its source");
        };
        assert_eq!(image.dimensions(), (ICON_SIZE, ICON_SIZE));
        assert_eq!(image.get_pixel(128, 128), &green);
        assert_eq!(image.get_pixel(128, 0)[3], 0);
        assert!(matches!(
            Artwork::load(root, IconTarget::Application, &IconChoice::Custom),
            Artwork::Default
        ));

        let red = |pixel: &[u8]| pixel == [0xf0, 0x54, 0x5e, 255];
        assert!(
            !artwork
                .tray(32, false)
                .unwrap()
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| red(pixel))
        );
        assert!(
            artwork
                .tray(32, true)
                .unwrap()
                .pixels
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| red(pixel))
        );
    }
}
