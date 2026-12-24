//! A call's camera frames on the camera worker's standard input
//! ([`super::Job::Cameras`]), after the job's line: each a kind byte, then
//! its fields in little-endian order. A frame's bytes go as they are,
//! rather than as JSON.
//!
//! - `f`: a frame. The sender's user id (8 bytes), the codec's RTP payload
//!   type (1), flags (1: keyframe 1, flipped 2), quarter turns (1), the
//!   frame's length (4), and the frame.
//! - `g`: forget a camera's decoder. The user id (8 bytes).
//! - `s`: stop, as the `stop` line every worker is told ends.

use std::io::{ErrorKind, IoSlice, Read, Write};

use anyhow::{Context, Result};
use icebreak_discord_voice_net::{
    call_video::VideoFrame,
    rtp::{Codec, Orientation},
};

const FRAME: u8 = b'f';
const FORGET: u8 = b'g';
const STOP: u8 = b's';
/// The largest frame a camera sends; more means the input is broken.
const MOST_BYTES: usize = 16 << 20;

/// What the camera worker is told.
pub(super) enum Told {
    Frame,
    Forget(u64),
    Stop,
}

fn write_all_vectored(output: &mut dyn Write, mut a: &[u8], mut b: &[u8]) -> std::io::Result<()> {
    while !a.is_empty() || !b.is_empty() {
        let written = if a.is_empty() {
            output.write(b)
        } else if b.is_empty() {
            output.write(a)
        } else {
            output.write_vectored(&[IoSlice::new(a), IoSlice::new(b)])
        };
        match written {
            Ok(0) => return Err(ErrorKind::WriteZero.into()),
            Ok(n) => {
                if n >= a.len() {
                    b = &b[n - a.len()..];
                    a = &[];
                } else {
                    a = &a[n..];
                }
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

pub(super) fn write_frame(output: &mut dyn Write, frame: &VideoFrame) -> Result<()> {
    let flags = u8::from(frame.keyframe) | u8::from(frame.orientation.flip) << 1;
    let length = u32::try_from(frame.data.len()).context("a camera frame too large")?;
    let mut header = [0; 16];
    header[0] = FRAME;
    header[1..9].copy_from_slice(&frame.user.to_le_bytes());
    header[9] = frame.codec.payload_types().0;
    header[10] = flags;
    header[11] = frame.orientation.turns;
    header[12..16].copy_from_slice(&length.to_le_bytes());
    write_all_vectored(output, &header, &frame.data)?;
    Ok(())
}

pub(super) fn write_forget(output: &mut dyn Write, user: u64) -> Result<()> {
    let mut message = [0; 9];
    message[0] = FORGET;
    message[1..].copy_from_slice(&user.to_le_bytes());
    output.write_all(&message)?;
    Ok(())
}

/// The next message, reusing `frame`'s buffer when [`Told::Frame`] arrives;
/// [`Told::Stop`] also when the input ends.
pub(super) fn read_into(input: &mut dyn Read, frame: &mut VideoFrame) -> Result<Told> {
    let mut kind = [0];
    if input.read(&mut kind)? == 0 {
        return Ok(Told::Stop);
    }
    let mut user = [0; 8];
    match kind[0] {
        FRAME => {
            let mut header = [0; 15];
            input.read_exact(&mut header)?;
            user.copy_from_slice(&header[..8]);
            let codec = Codec::from_payload_type(header[8]).context("an unknown codec")?;
            let length = u32::from_le_bytes(header[11..15].try_into()?) as usize;
            anyhow::ensure!(length <= MOST_BYTES, "a camera frame of {length} bytes");
            frame.data.resize(length, 0);
            input.read_exact(&mut frame.data)?;
            frame.user = u64::from_le_bytes(user);
            frame.codec = codec;
            frame.keyframe = header[9] & 1 != 0;
            frame.orientation = Orientation {
                turns: header[10] & 3,
                flip: header[9] & 2 != 0,
            };
            Ok(Told::Frame)
        }
        FORGET => {
            input.read_exact(&mut user)?;
            Ok(Told::Forget(u64::from_le_bytes(user)))
        }
        STOP => Ok(Told::Stop),
        other => anyhow::bail!("unknown camera message {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_cross_as_they_were_sent() {
        let frame = VideoFrame {
            user: 1_234_567_890_123,
            codec: Codec::Av1,
            data: vec![1, 2, 3, 4, 5],
            keyframe: true,
            orientation: Orientation {
                turns: 3,
                flip: true,
            },
        };
        let mut wire = vec![];
        write_frame(&mut wire, &frame).unwrap();
        write_forget(&mut wire, 77).unwrap();
        wire.extend_from_slice(b"stop\n");
        let mut input = wire.as_slice();
        let mut read_back = VideoFrame {
            user: 0,
            codec: Codec::H264,
            data: Vec::new(),
            keyframe: false,
            orientation: Orientation::default(),
        };
        assert!(matches!(
            read_into(&mut input, &mut read_back).unwrap(),
            Told::Frame
        ));
        assert_eq!(read_back.user, frame.user);
        assert_eq!(read_back.codec, Codec::Av1);
        assert_eq!(read_back.data, frame.data);
        assert!(read_back.keyframe);
        assert_eq!(read_back.orientation, frame.orientation);
        assert!(matches!(
            read_into(&mut input, &mut read_back).unwrap(),
            Told::Forget(77)
        ));
        assert!(matches!(
            read_into(&mut input, &mut read_back).unwrap(),
            Told::Stop
        ));
        assert!(matches!(
            read_into(&mut &[][..], &mut read_back).unwrap(),
            Told::Stop
        ));
    }
}
