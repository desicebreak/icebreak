//! Off Linux, what no GPU decodes of a watched stream: it decodes on the
//! CPU, each picture scaled to the size the window draws it and written to
//! the frames file as RGBA. Where the GPU decodes (Windows on x86-64),
//! only VP8 does.

use icebreak_discord_voice_net::stream_connection::ReceivedFrame;
use icebreak_model::picture::Turn;

use super::*;
use crate::decode::Decoder;

/// What the CPU decodes here, most wanted first.
const DECODES: &[Codec] = if cfg!(d3d11va) {
    &[Codec::Vp8]
} else {
    crate::decode::DECODES
};

#[derive(Default)]
pub(super) struct CpuWatch {
    decoder: Option<Decoder>,
    /// A picture of the size shown, which one that doesn't fit scales
    /// through, and the same turned upright.
    scratch: Vec<u8>,
    turned: Vec<u8>,
}

impl CpuWatch {
    pub(super) fn open() -> Option<Self> {
        Some(Self::default())
    }

    pub(super) fn decodes(&self) -> Vec<Codec> {
        DECODES.to_vec()
    }

    pub(super) fn takes(&self, codec: Codec) -> bool {
        DECODES.contains(&codec)
    }

    pub(super) fn engine(&self) -> &str {
        self.decoder.as_ref().map_or("", Decoder::engine)
    }

    /// Decodes `frame`, and writes its picture to `writer` if `show`, at
    /// most `bounds`. The picture's size, if the frame made one.
    pub(super) fn decode(
        &mut self,
        frame: &ReceivedFrame,
        writer: &mut Writer,
        bounds: (u32, u32),
        show: bool,
    ) -> Result<Option<(u32, u32)>> {
        let Self {
            decoder,
            scratch,
            turned,
        } = self;
        if decoder
            .as_ref()
            .is_none_or(|decoder| decoder.codec() != frame.codec)
        {
            *decoder = Some(Decoder::new(frame.codec)?);
        }
        let Some(decoder) = decoder.as_mut() else {
            return Ok(None);
        };
        // At the size the window draws it, which is mostly smaller than the
        // stream's: scaling the picture before it's made RGBA costs less
        // than the window scaling the RGBA.
        let most = match writer.wanted() {
            Some((width, height)) => (width.min(bounds.0), height.min(bounds.1)),
            None => bounds,
        };
        let Some(picture) = decoder.decode(&frame.data)? else {
            return Ok(None);
        };
        if show {
            let turn = Turn {
                turns: frame.orientation.turns,
                flip: frame.orientation.flip,
            };
            show_stream_picture(writer, picture.i420(), turn, most, scratch, turned);
        }
        Ok(Some((picture.width, picture.height)))
    }
}

pub(super) fn show_stream_picture(
    writer: &mut Writer,
    picture: I420<'_>,
    turn: Turn,
    maximum: (u32, u32),
    scratch: &mut Vec<u8>,
    turned: &mut Vec<u8>,
) -> (u32, u32) {
    let (width, height) = turn.upright(picture.width, picture.height);
    let size = if writer.fits(width, height) && width <= maximum.0 && height <= maximum.1 {
        (width, height)
    } else {
        fit(width, height, maximum)
    };
    writer.write(size.0, size.1, |pixels| {
        picture.to_rgba_turned(scratch, turned, pixels, size, turn);
    });
    size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_mobile_streams_upright_when_the_phone_turns() {
        // Left half dark, right half light, sent as landscape pixels.
        let y: Vec<_> = (0..32)
            .map(|index| if index % 8 < 4 { 16 } else { 235 })
            .collect();
        let (u, v) = ([128; 8], [128; 8]);
        let picture = I420 {
            width: 8,
            height: 4,
            y: &y,
            u: &u,
            v: &v,
            strides: [8, 4, 4],
        };
        for maximum in [(8, 8), (8, 4)] {
            let frames = Frames::create(maximum.0, maximum.1).unwrap();
            let mut writer = Writer::open(&frames.path().unwrap()).unwrap();
            let (mut scratch, mut turned) = (vec![], vec![]);
            // Landscape, both portrait directions, upside down, then back.
            for turns in [0, 1, 3, 2, 0] {
                let size = show_stream_picture(
                    &mut writer,
                    picture,
                    Turn { turns, flip: false },
                    maximum,
                    &mut scratch,
                    &mut turned,
                );
                let expected = if turns % 2 == 1 {
                    if maximum.1 == 4 { (2, 4) } else { (4, 8) }
                } else {
                    (8, 4)
                };
                assert_eq!(size, expected);
                let shown = frames
                    .take(|width, height, rgba| {
                        ((width, height), rgba[0] > 128, rgba[rgba.len() - 4] > 128)
                    })
                    .unwrap();
                assert_eq!(shown, (expected, turns >= 2, turns < 2));
            }
        }
    }
}
