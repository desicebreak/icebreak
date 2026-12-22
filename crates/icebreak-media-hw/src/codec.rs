//! What a GPU decodes and encodes in hardware, codec by codec, and the
//! codec lists a service builds from it.

use serde::{Deserialize, Serialize};

/// The video codecs a stream or a call may carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoCodec {
    H264,
    H265,
    Av1,
    Vp9,
    Vp8,
}

impl VideoCodec {
    /// Every codec, most wanted first: the order Icebreak offers them in.
    /// AV1 and H265 compress best; H264 is what every peer has; VP9 and
    /// VP8 are receive-only where the GPU supports them.
    pub const ALL: [Self; 5] = [Self::Av1, Self::H265, Self::H264, Self::Vp9, Self::Vp8];

    /// The codecs that are only ever done in hardware: no CPU codec stands
    /// in for them when the GPU can't.
    pub fn hardware_only(self) -> bool {
        matches!(self, Self::H264 | Self::H265 | Self::Av1)
    }

    /// An H264 or H265 frame in Annex B without the zero bytes after its
    /// last NAL unit, which never ends in one: the padding an encoder adds
    /// to hold a constant bitrate, which Intel's drivers make half of each
    /// frame of a still screen, which the link would carry for nothing.
    /// Other codecs may end in zero, so their frames pass through unchanged.
    pub fn unpadded(self, frame: &[u8]) -> &[u8] {
        if !matches!(self, Self::H264 | Self::H265) {
            return frame;
        }
        let end = frame
            .iter()
            .rposition(|&byte| byte != 0)
            .map_or(0, |last| last + 1);
        &frame[..end]
    }
}

/// Which way a codec runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Decode,
    Encode,
}

/// Whether one GPU decodes and encodes one codec.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Support {
    pub decode: bool,
    pub encode: bool,
}

impl Support {
    pub fn has(self, direction: Direction) -> bool {
        match direction {
            Direction::Decode => self.decode,
            Direction::Encode => self.encode,
        }
    }
}

/// What one GPU (a render node on Linux) does in hardware, per codec and
/// direction: a probe's answer. The default does nothing, as a machine with
/// no GPU, or one whose driver didn't open.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    /// The GPU, as the log and the call's details name it: the render node
    /// and its driver on Linux, such as `renderD128 (iHD)`.
    pub gpu: String,
    pub h264: Support,
    pub h265: Support,
    pub av1: Support,
    pub vp9: Support,
    /// VP8 is receive-only. Older capability records predate the probe.
    #[serde(default)]
    pub vp8: Support,
    /// The codecs whose 10-bit streams decode into pictures the window
    /// shows, most wanted first. Services don't declare it: Discord's codec
    /// lists say nothing of depth.
    #[serde(default)]
    pub ten_bit: Vec<VideoCodec>,
}

impl Capabilities {
    /// A GPU that decodes those of `codecs` it says it does: `decodes` is
    /// asked of each at 8 bits, and at 10. A codec counts at 8 bits, which
    /// every stream starts in; its 10-bit streams only beside them.
    pub fn decoding(
        gpu: String,
        codecs: &[VideoCodec],
        mut decodes: impl FnMut(VideoCodec, bool) -> bool,
    ) -> Self {
        let mut capabilities = Self {
            gpu,
            ..Self::default()
        };
        let wanted = VideoCodec::ALL.into_iter();
        for codec in wanted.filter(|codec| codecs.contains(codec)) {
            if !decodes(codec, false) {
                continue;
            }
            capabilities.support_mut(codec).decode = true;
            if decodes(codec, true) {
                capabilities.ten_bit.push(codec);
            }
        }
        capabilities
    }

    pub fn support(&self, codec: VideoCodec) -> Support {
        match codec {
            VideoCodec::H264 => self.h264,
            VideoCodec::H265 => self.h265,
            VideoCodec::Av1 => self.av1,
            VideoCodec::Vp9 => self.vp9,
            VideoCodec::Vp8 => self.vp8,
        }
    }

    pub fn support_mut(&mut self, codec: VideoCodec) -> &mut Support {
        match codec {
            VideoCodec::H264 => &mut self.h264,
            VideoCodec::H265 => &mut self.h265,
            VideoCodec::Av1 => &mut self.av1,
            VideoCodec::Vp9 => &mut self.vp9,
            VideoCodec::Vp8 => &mut self.vp8,
        }
    }

    pub fn has(&self, codec: VideoCodec, direction: Direction) -> bool {
        self.support(codec).has(direction)
    }

    /// The codecs this GPU does `direction`, most wanted first.
    pub fn codecs(&self, direction: Direction) -> Vec<VideoCodec> {
        VideoCodec::ALL
            .into_iter()
            .filter(|&codec| self.has(codec, direction))
            .collect()
    }

    /// Every codec the GPU does either way, most wanted first, with whether
    /// it encodes and decodes it: what a voice connection declares. Discord
    /// picks a send codec every participant decodes, so a codec this GPU
    /// can't do one way is declared with that flag off, never left out of
    /// the other. Nothing for a GPU that does no video at all.
    pub fn declared(&self) -> Vec<(VideoCodec, Support)> {
        VideoCodec::ALL
            .into_iter()
            .map(|codec| (codec, self.support(codec)))
            .filter(|(_, support)| support.decode || support.encode)
            .collect()
    }

    /// Whether video works at all here: H264 is the codec every peer falls
    /// back to, so a GPU without it, both ways, can't take part.
    pub fn video(&self, direction: Direction) -> bool {
        self.has(VideoCodec::H264, direction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn intel_gen12() -> Capabilities {
        Capabilities {
            gpu: "renderD128 (iHD)".into(),
            h264: Support {
                decode: true,
                encode: true,
            },
            h265: Support {
                decode: true,
                encode: true,
            },
            av1: Support {
                decode: true,
                encode: false,
            },
            vp9: Support {
                decode: true,
                encode: false,
            },
            vp8: Support::default(),
            ten_bit: vec![VideoCodec::Av1, VideoCodec::H265],
        }
    }

    #[test]
    fn lists_what_the_gpu_does_most_wanted_first() {
        let gpu = intel_gen12();
        assert_eq!(
            gpu.codecs(Direction::Decode),
            [
                VideoCodec::Av1,
                VideoCodec::H265,
                VideoCodec::H264,
                VideoCodec::Vp9
            ]
        );
        assert_eq!(
            gpu.codecs(Direction::Encode),
            [VideoCodec::H265, VideoCodec::H264]
        );
        // AV1 is declared to decode only; VP8 not at all, as this GPU has none.
        let declared = gpu.declared();
        assert_eq!(declared[0].0, VideoCodec::Av1);
        assert!(declared[0].1.decode && !declared[0].1.encode);
        assert!(declared.iter().all(|(codec, _)| *codec != VideoCodec::Vp8));
        assert!(gpu.video(Direction::Decode) && gpu.video(Direction::Encode));
    }

    #[test]
    fn no_gpu_declares_nothing() {
        let none = Capabilities::default();
        assert!(none.declared().is_empty());
        assert!(!none.video(Direction::Decode));
        assert!(VideoCodec::Av1.hardware_only() && !VideoCodec::Vp9.hardware_only());
    }

    #[test]
    fn a_probe_offers_what_decodes_and_10_bit_only_beside_8() {
        use VideoCodec::{Av1, H264, H265};
        // As an older GPU: no AV1, no 10-bit H264, HEVC to 10 bits; and one
        // that claims AV1 at 10 bits only.
        let gpu =
            Capabilities::decoding(
                "GPU".into(),
                &[H264, H265, Av1],
                |codec, ten_bit| match codec {
                    Av1 => ten_bit,
                    H265 => true,
                    _ => !ten_bit,
                },
            );
        assert_eq!(gpu.codecs(Direction::Decode), [H265, H264]);
        assert_eq!(gpu.ten_bit, [H265]);
        assert!(gpu.codecs(Direction::Encode).is_empty());
        let none = Capabilities::decoding("GPU".into(), &[H264], |_, _| false);
        assert!(none.declared().is_empty());
    }

    #[test]
    fn crosses_processes_as_json() {
        let gpu = intel_gen12();
        let line = serde_json::to_string(&gpu).unwrap();
        assert_eq!(serde_json::from_str::<Capabilities>(&line).unwrap(), gpu);
    }
}
