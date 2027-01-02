//! Pictures decoded for the timeline: stills, animations, SVG and Lottie, each
//! shrunk to fit and kept within its limits.
use icebreak_model::chat::*;

mod pack;
#[cfg(unix)]
mod shelf;
pub use pack::pack;
#[cfg(unix)]
pub use shelf::shelve_in;

/// The width and height a picture is stored at, from its header alone.
pub fn picture_size(data: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// Decode an image with dimension and allocation limits, then shrink it for the timeline.
#[cfg(any(feature = "matrix", test))]
pub fn decode_preview(data: &[u8]) -> Option<Picture> {
    decode_picture(data, PREVIEW_WIDTH, PREVIEW_HEIGHT)
}

/// Decode an image for the viewer, shrunk to fit a large window.
#[cfg(any(feature = "matrix", test))]
pub fn decode_view(data: &[u8]) -> Option<Picture> {
    decode_picture(data, VIEW_WIDTH, VIEW_HEIGHT)
}

/// Decode an image with dimension and allocation limits, shrunk to fit `width`
/// by `height`. A smaller image keeps its size: enlarging it would blur it
/// and cost memory, and the viewer sizes images from their own dimensions.
pub fn decode_picture(data: &[u8], width: u32, height: u32) -> Option<Picture> {
    decode_kept_picture(data.into(), width, height, None)
}

/// The picture in `file`, as [`decode_picture`] decodes one, read where it
/// is: none of it is copied to memory, and an animation's frames come from
/// the file as they show.
pub fn decode_picture_at(file: &std::path::Path, width: u32, height: u32) -> Option<Picture> {
    let opened = std::fs::File::open(file).ok()?;
    // SAFETY: Icebreak's own files, which nothing changes while they're read.
    let data = unsafe { memmap2::Mmap::map(&opened) }.ok()?;
    decode_kept_picture((&data[..]).into(), width, height, Some(file))
}

/// A Lottie sticker's JSON, decoded as [`decode_picture`] decodes a picture.
/// Only what [`icebreak_discord_proto::ready::lottie_sticker`] names comes here:
/// ThorVG's parser never sees pictures from anyone else.
#[cfg(feature = "discord")]
pub fn decode_lottie(data: &[u8], width: u32, height: u32) -> Option<Picture> {
    decode_kept_lottie(data, width, height, None)
}

/// [`decode_lottie`] for the JSON in `file`.
#[cfg(all(test, feature = "discord"))]
pub fn decode_lottie_at(file: &std::path::Path, width: u32, height: u32) -> Option<Picture> {
    decode_kept_lottie(&std::fs::read(file).ok()?, width, height, Some(file))
}

#[cfg(feature = "discord")]
fn decode_kept_lottie(
    data: &[u8],
    width: u32,
    height: u32,
    kept: Option<&std::path::Path>,
) -> Option<Picture> {
    let mut frames = crate::lottie::Frames::new(data, width, height)?;
    Some(Picture {
        width: frames.width,
        height: frames.height,
        rgba: Pixels::new(frames.width, frames.height, frames.next()?),
        animation: Some(Animation {
            delays: std::mem::take(&mut frames.delays),
            plays: 0,
            file: AnimationFile::of(data, kept),
            format: AnimationFormat::Lottie,
            decoder: FrameDecoder(animation_frames),
        }),
    })
}

/// Discord serves ordinary icons and avatars at this size.
#[cfg(feature = "discord")]
pub const ICON_SIDE: u32 = 128;

/// An owned input lets the first fitted copy replace the source pixels.
#[cfg(feature = "discord")]
pub fn decode_icon(data: Vec<u8>) -> Option<Picture> {
    decode_kept_picture(data.into(), ICON_SIDE, ICON_SIDE, None)
}

/// [`decode_picture`], with an animation reading its frames from `kept`
/// when it's `data`'s file, rather than from a copy of `data`.
fn decode_kept_picture(
    input: std::borrow::Cow<'_, [u8]>,
    width: u32,
    height: u32,
    kept: Option<&std::path::Path>,
) -> Option<Picture> {
    let data = input.as_ref();
    #[cfg(feature = "discord")]
    if crate::video::is_video(data) {
        return crate::video::decode_kept_animation(data, width, height, kept);
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let format = reader.format()?;
    if let Some(animation) = decode_animation(data, format, width, height, kept) {
        return Some(animation);
    }
    reader.limits(picture_limits());
    let decoded = reader.decode().ok()?;
    // Only keep an icon's source when it saves at least a quarter of the
    // pixels and restoring it never involves a large decode or resize.
    #[cfg(feature = "discord")]
    if format == image::ImageFormat::Png
        && decoded.width() == ICON_SIDE
        && decoded.height() == ICON_SIDE
        && input.len() < (ICON_SIDE * ICON_SIDE * 3) as usize
        && let std::borrow::Cow::Owned(png) = input
    {
        let mut picture = still_picture(decoded, width, height);
        let source = IconSource {
            first: Some(picture.rgba),
            png: png.into_boxed_slice(),
        };
        picture.rgba = Pixels(Storage::Icon(Box::new(Icon {
            source: std::sync::Mutex::new(source),
            full: std::sync::OnceLock::new(),
            restore: restore_icon,
        })));
        return Some(picture);
    }
    Some(still_picture(decoded, width, height))
}

fn picture_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    limits
}

/// Read a still directly from the encrypted cache's seekable reader.
/// Animations and videos need the frame index built by decode_picture.
#[cfg(feature = "discord")]
pub fn read_still(
    mut input: impl std::io::BufRead + std::io::Seek,
    width: u32,
    height: u32,
) -> Option<Picture> {
    use image::{
        ImageFormat,
        codecs::{png::PngDecoder, webp::WebPDecoder},
    };

    // As ImageReader::decode does, reserve the output before handing
    // the decoder the remaining budget.
    fn decode(mut decoder: impl image::ImageDecoder) -> Option<image::DynamicImage> {
        let mut limits = picture_limits();
        limits.reserve(decoder.total_bytes()).ok()?;
        decoder.set_limits(limits).ok()?;
        image::DynamicImage::from_decoder(decoder).ok()
    }

    let mut reader = image::ImageReader::new(&mut input)
        .with_guessed_format()
        .ok()?;
    let decoded = match reader.format()? {
        ImageFormat::Jpeg => {
            reader.limits(picture_limits());
            reader.decode().ok()?
        }
        ImageFormat::Png => {
            let png = PngDecoder::with_limits(reader.into_inner(), picture_limits()).ok()?;
            if png.is_apng().ok()? {
                return None;
            }
            decode(png)?
        }
        ImageFormat::WebP => {
            let webp = WebPDecoder::new(reader.into_inner()).ok()?;
            if webp.has_animation() {
                return None;
            }
            decode(webp)?
        }
        _ => return None,
    };
    // A decoder may stop at the last pixel. Read through the end so
    // the encrypted cache also authenticates the final chunk.
    std::io::copy(&mut input, &mut std::io::sink()).ok()?;
    Some(still_picture(decoded, width, height))
}

fn still_picture(decoded: image::DynamicImage, width: u32, height: u32) -> Picture {
    let picture = if decoded.width() > width || decoded.height() > height {
        decoded.thumbnail(width, height)
    } else {
        decoded
    }
    .into_rgba8();
    Picture {
        width: picture.width(),
        height: picture.height(),
        rgba: Pixels::new(picture.width(), picture.height(), picture.into_raw()),
        animation: None,
    }
}

/// An SVG drawn to fit `width` by `height`, keeping its shape. Only for Discord's
/// own assets: [`decode_picture`] leaves SVGs out, as anyone can upload a file.
pub fn decode_svg(data: &[u8], width: u32, height: u32) -> Option<Picture> {
    use resvg::{tiny_skia, usvg};
    let tree =
        usvg::Tree::from_data(data, &usvg::Options::default(), &usvg::Resolvers::default()).ok()?;
    let size = tree.size();
    let scale = (width as f32 / size.width()).min(height as f32 / size.height());
    let (w, h) = (
        ((size.width() * scale).round() as u32).max(1),
        ((size.height() * scale).round() as u32).max(1),
    );
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // tiny-skia keeps premultiplied colour; pictures hold straight alpha.
    let mut rgba = pixmap.take();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = *pixel;
        if a != 0
            && a != 255
            && let Some(demultiplied) =
                tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, a).map(|p| p.demultiply())
        {
            *pixel = [
                demultiplied.red(),
                demultiplied.green(),
                demultiplied.blue(),
                demultiplied.alpha(),
            ];
        }
    }
    Some(Picture {
        width: w,
        height: h,
        rgba: Pixels::new(w, h, rgba),
        animation: None,
    })
}

/// An animated GIF, PNG or WebP, shrunk to fit `width` by `height`; none for
/// a still picture, or when its first frame fails. Only the first frame is
/// decoded: the others' timings come from their headers, so a long GIF opens
/// as fast as a short one, and a frame that fails later leaves the one
/// before it showing.
fn decode_animation(
    data: &[u8],
    format: image::ImageFormat,
    width: u32,
    height: u32,
    kept: Option<&std::path::Path>,
) -> Option<Picture> {
    use image::ImageFormat;
    let format = match format {
        ImageFormat::Gif => AnimationFormat::Gif,
        ImageFormat::Png => AnimationFormat::Png,
        ImageFormat::WebP => AnimationFormat::WebP,
        _ => return None,
    };
    let delays = frame_delays(data, format)?;
    (delays.len() > 1).then_some(())?;
    let ((full_width, full_height), mut frames) = image_frames(std::io::Cursor::new(data), format)?;
    let (width, height) = fit(full_width, full_height, width, height);
    let first = shrink(frames.next()?.ok()?.into_buffer(), width, height);
    Some(Picture {
        width,
        height,
        rgba: Pixels::new(width, height, first),
        animation: Some(Animation {
            delays,
            plays: if format == AnimationFormat::Png {
                apng_plays(data)
            } else {
                0
            },
            file: AnimationFile::of(data, kept),
            format,
            decoder: FrameDecoder(animation_frames),
        }),
    })
}

/// How long each frame of a GIF, an animated PNG or a WebP shows, in
/// milliseconds, read from the frames' headers without decoding a picture,
/// as the image crate gives them.
pub(super) fn frame_delays(data: &[u8], format: AnimationFormat) -> Option<Vec<u32>> {
    let delays = match format {
        AnimationFormat::Gif => gif_delays(data),
        AnimationFormat::Png => apng_delays(data)?,
        AnimationFormat::WebP => webp_delays(data)?,
        AnimationFormat::Video | AnimationFormat::Lottie => return None,
    };
    // Browsers show frames meant for under 20 ms for 100 ms.
    Some(
        delays
            .into_iter()
            .map(|delay| if delay < 20 { 100 } else { delay })
            .collect(),
    )
}

/// A GIF's frames' delays, which it gives in hundredths of a second, up to
/// the first that fails.
fn gif_delays(data: &[u8]) -> Vec<u32> {
    let mut options = gif::DecodeOptions::new();
    options.set_color_output(gif::ColorOutput::Indexed);
    options.skip_frame_decoding(true);
    let Ok(mut decoder) = options.read_info(data) else {
        return vec![];
    };
    let mut delays = Vec::new();
    while let Ok(Some(frame)) = decoder.read_next_frame() {
        delays.push(u32::from(frame.delay) * 10);
    }
    delays
}

/// An animated PNG's frames' delays, from their `fcTL` chunks, as fractions
/// of a second; as many as its `acTL` says it has.
fn apng_delays(data: &[u8]) -> Option<Vec<u32>> {
    (data.get(..8)? == b"\x89PNG\r\n\x1a\n").then_some(())?;
    let number = |bytes: &[u8]| u16::from_be_bytes([bytes[0], bytes[1]]);
    let mut count = None;
    let mut delays = Vec::new();
    let mut at = 8usize;
    while let Some(header) = data.get(at..at + 8) {
        let size = u32::from_be_bytes(header[..4].try_into().ok()?) as usize;
        let body = data.get(at + 8..(at + 8).checked_add(size)?)?;
        match &header[4..] {
            b"acTL" => count = Some(u32::from_be_bytes(body.get(..4)?.try_into().ok()?)),
            b"fcTL" => {
                let numerator = u32::from(number(body.get(20..22)?));
                let denominator = match number(body.get(22..24)?) {
                    // As the standard says.
                    0 => 100,
                    denominator => u32::from(denominator),
                };
                delays.push(numerator * 1000 / denominator);
            }
            b"IEND" => break,
            _ => {}
        }
        // Then the chunk's checksum.
        at += 12 + size;
    }
    delays.truncate(usize::try_from(count?).ok()?);
    Some(delays)
}

/// How many times an animated PNG says it plays, from its `acTL` chunk; 0
/// for ever, as the standard says.
fn apng_plays(data: &[u8]) -> u32 {
    let mut at = 8usize;
    while let Some(header) = data.get(at..at + 8) {
        let Ok(size) = <[u8; 4]>::try_from(&header[..4]).map(u32::from_be_bytes) else {
            return 0;
        };
        if &header[4..] == b"acTL" {
            return data
                .get(at + 12..at + 16)
                .and_then(|plays| <[u8; 4]>::try_from(plays).ok())
                .map_or(0, u32::from_be_bytes);
        }
        if &header[4..] == b"IDAT" {
            return 0;
        }
        at += 12 + size as usize;
    }
    0
}

/// An animated WebP's frames' durations, in milliseconds, from their `ANMF`
/// chunks.
fn webp_delays(data: &[u8]) -> Option<Vec<u32>> {
    (data.get(..4)? == b"RIFF" && data.get(8..12)? == b"WEBP").then_some(())?;
    let mut delays = Vec::new();
    let mut at = 12usize;
    while let Some(header) = data.get(at..at + 8) {
        let size = u32::from_le_bytes(header[4..].try_into().ok()?) as usize;
        if &header[..4] == b"ANMF" {
            // After the frame's offset and size, three bytes each.
            let duration = data.get(at + 20..at + 23)?;
            delays.push(u32::from_le_bytes([
                duration[0],
                duration[1],
                duration[2],
                0,
            ]));
        }
        // Chunks are padded to an even size.
        at = at.checked_add(8 + size + size % 2)?;
    }
    Some(delays)
}

/// An animated GIF, PNG or WebP's size and frames, which decode as they're
/// taken; none for a still picture.
pub(super) fn image_frames<'a>(
    cursor: impl std::io::BufRead + std::io::Seek + 'a,
    format: AnimationFormat,
) -> Option<((u32, u32), image::Frames<'a>)> {
    use image::{AnimationDecoder, ImageDecoder, codecs};
    // Every frame is drawn on a canvas of the full size, and a tiny file
    // can claim a huge one: these keep a sent animation from taking
    // gigabytes.
    const MAX_SIDE: u32 = 8192;
    const MAX_PIXELS: u64 = 4096 * 4096;
    let fits = |(w, h): (u32, u32)| {
        (w <= MAX_SIDE && h <= MAX_SIDE && u64::from(w) * u64::from(h) <= MAX_PIXELS)
            .then_some((w, h))
    };
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(256 * 1024 * 1024);
    match format {
        AnimationFormat::Gif => {
            let mut decoder = codecs::gif::GifDecoder::new(cursor).ok()?;
            let size = fits(decoder.dimensions())?;
            decoder.set_limits(limits).ok()?;
            Some((size, decoder.into_frames()))
        }
        AnimationFormat::Png => {
            let decoder = codecs::png::PngDecoder::with_limits(cursor, limits).ok()?;
            decoder.is_apng().ok()?.then_some(())?;
            let size = fits(decoder.dimensions())?;
            Some((size, decoder.apng().ok()?.into_frames()))
        }
        AnimationFormat::WebP => {
            let mut decoder = codecs::webp::WebPDecoder::new(cursor).ok()?;
            decoder.has_animation().then_some(())?;
            let size = fits(decoder.dimensions())?;
            decoder.set_limits(limits).ok()?;
            Some((size, decoder.into_frames()))
        }
        AnimationFormat::Video | AnimationFormat::Lottie => None,
    }
}

/// A frame as RGBA at `width` by `height`, which it's no smaller than.
pub(super) fn shrink(frame: image::RgbaImage, width: u32, height: u32) -> Vec<u8> {
    if frame.dimensions() == (width, height) {
        frame.into_raw()
    } else {
        image::imageops::thumbnail(&frame, width, height).into_raw()
    }
}

/// `width` by `height` shrunk to fit `max_width` by `max_height`, never
/// enlarged, keeping its shape.
pub fn fit(width: u32, height: u32, max_width: u32, max_height: u32) -> (u32, u32) {
    let scale = f64::min(
        1.0,
        f64::min(
            f64::from(max_width) / f64::from(width),
            f64::from(max_height) / f64::from(height),
        ),
    );
    let side = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    (side(width), side(height))
}

/// A video's animation, whose frames show for `delays`: `data`, read from
/// `kept` when that's its file.
#[cfg(feature = "discord")]
pub fn video_animation(data: &[u8], kept: Option<&std::path::Path>, delays: Vec<u32>) -> Animation {
    Animation {
        delays,
        plays: 0,
        file: AnimationFile::of(data, kept),
        format: AnimationFormat::Video,
        decoder: FrameDecoder(animation_frames),
    }
}

/// An icon's pixels again, from the PNG [`Icon`] kept.
#[cfg(feature = "discord")]
fn restore_icon(png: &[u8]) -> Option<Pixels> {
    decode_picture(png, ICON_SIDE, ICON_SIDE).map(|picture| picture.rgba)
}

/// An animation's frames from the first, as RGBA at `width` by `height`, each
/// decoded as it's taken: what [`FrameDecoder`] hands every animation these
/// decoders make.
pub fn animation_frames(
    format: AnimationFormat,
    file: AnimationReader,
    width: u32,
    height: u32,
) -> Box<dyn Iterator<Item = Vec<u8>>> {
    match format {
        #[cfg(feature = "discord")]
        AnimationFormat::Lottie => {
            let frames = match file {
                // The JSON held already, rather than a copy of it.
                AnimationReader::Memory(data) => {
                    crate::lottie::Frames::new(data.get_ref(), width, height)
                }
                file => {
                    use std::io::Read;
                    let mut data = Vec::new();
                    file.take(crate::lottie::MAX_BYTES as u64 + 1)
                        .read_to_end(&mut data)
                        .ok()
                        .and_then(|_| crate::lottie::Frames::new(&data, width, height))
                }
            };
            match frames {
                Some(frames) => Box::new(frames),
                None => Box::new(std::iter::empty()),
            }
        }
        #[cfg(feature = "discord")]
        AnimationFormat::Video => crate::video::frames(file, width, height),
        format => match image_frames(file, format) {
            Some((_, frames)) => Box::new(
                frames
                    .map_while(Result::ok)
                    .map(move |frame| shrink(frame.into_buffer(), width, height)),
            ),
            None => Box::new(std::iter::empty()),
        },
    }
}

#[cfg(test)]
mod apng_plays_tests {
    use super::apng_plays;

    #[test]
    fn an_animated_png_says_how_many_times_it_plays() {
        let chunk = |name: &[u8; 4], body: &[u8]| {
            let mut bytes = (body.len() as u32).to_be_bytes().to_vec();
            bytes.extend_from_slice(name);
            bytes.extend_from_slice(body);
            bytes.extend_from_slice(&[0; 4]);
            bytes
        };
        let png = |plays: u32| {
            let mut data = b"\x89PNG\r\n\x1a\n".to_vec();
            data.extend(chunk(b"IHDR", &[0; 13]));
            let mut control = 2u32.to_be_bytes().to_vec();
            control.extend_from_slice(&plays.to_be_bytes());
            data.extend(chunk(b"acTL", &control));
            data.extend(chunk(b"IDAT", &[0]));
            data
        };
        assert_eq!(apng_plays(&png(1)), 1);
        assert_eq!(apng_plays(&png(0)), 0, "for ever");
        assert_eq!(apng_plays(b"not a picture"), 0);
    }
}

#[cfg(test)]
mod tests;
