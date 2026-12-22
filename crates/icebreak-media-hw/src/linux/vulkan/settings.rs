//! What a session encodes with: the hints its video profile carries, the
//! driver's quality level, and the rate control's mode and virtual buffer.
//! A level or a mode is only ever one the driver says it has.

use vulkanalia::vk;

/// What an encoder asks of its driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// The ultra-low-latency tuning mode, rather than low latency.
    pub ultra_low_latency: bool,
    /// The content hint that says these are a desktop's pictures.
    pub desktop: bool,
    /// The quality level wanted, lowered to the driver's highest.
    pub quality_level: u32,
    /// Variable bitrate, capped at the target, rather than constant.
    pub vbr: bool,
    /// The rate control's virtual buffer, and how full it starts.
    pub buffer_ms: u32,
    pub initial_ms: u32,
    /// The lowest quantizer index asked of AV1, or 0 to leave it to the
    /// driver.
    pub min_q_index: u32,
}

impl Settings {
    /// What a stream's encoder asks for, as measured on NVIDIA with
    /// `testing/measure_vulkan_encode.py`: the first quality level, whose
    /// pictures are done soonest, and variable bitrate, which leaves a calm
    /// screen below the target. Low latency, not ultra low, which NVIDIA
    /// takes twice as long over. A quarter of a second's buffer, which
    /// keeps NVIDIA's bursts near what NVENC's half second does. No AV1
    /// quantizer index at the bottom: NVIDIA (620.85.02) can write a key
    /// frame at index 1 that no decoder reads.
    pub(super) const STREAM: Self = Self {
        ultra_low_latency: false,
        desktop: true,
        quality_level: 0,
        vbr: true,
        buffer_ms: 250,
        initial_ms: 125,
        min_q_index: 8,
    };

    /// The quality level to make a session at, of the `levels` its driver
    /// counts, from zero.
    pub(super) fn level(&self, levels: u32) -> u32 {
        self.quality_level.min(levels.saturating_sub(1))
    }

    /// The rate control mode of the `modes` its driver has: the one wanted,
    /// else the other, else the driver's own.
    pub(super) fn mode(
        &self,
        modes: vk::VideoEncodeRateControlModeFlagsKHR,
    ) -> vk::VideoEncodeRateControlModeFlagsKHR {
        type Mode = vk::VideoEncodeRateControlModeFlagsKHR;
        let wanted = if self.vbr {
            [Mode::VBR, Mode::CBR]
        } else {
            [Mode::CBR, Mode::VBR]
        };
        wanted
            .into_iter()
            .find(|&mode| modes.contains(mode))
            .unwrap_or(Mode::DEFAULT)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::av1, *};

    type Mode = vk::VideoEncodeRateControlModeFlagsKHR;

    #[test]
    fn a_stream_asks_for_no_added_work_and_capped_variable_bitrate() {
        let stream = Settings::STREAM;
        assert!(!stream.ultra_low_latency);
        assert!(stream.desktop);
        assert_eq!(stream.quality_level, 0);
        assert_eq!(
            stream.mode(Mode::DISABLED | Mode::CBR | Mode::VBR),
            Mode::VBR
        );
        assert_eq!((stream.buffer_ms, stream.initial_ms), (250, 125));
    }

    #[test]
    fn av1_is_never_asked_under_the_floor() {
        let counted = |min_q_index| vk::VideoEncodeAV1CapabilitiesKHR {
            min_q_index,
            max_q_index: 255,
            ..Default::default()
        };
        let floor = Settings::STREAM.min_q_index;
        // NVIDIA's broken key frames are at index 1.
        assert!(floor > 1);
        for (lowest, asked) in [(0, floor), (16, 16)] {
            let layer = av1::rate_control_layer(&counted(lowest), floor);
            assert_eq!(layer.use_min_q_index, vk::TRUE);
            assert_eq!(layer.min_q_index.intra_q_index, asked);
            assert_eq!(layer.min_q_index.predictive_q_index, asked);
        }
        let left = av1::rate_control_layer(&counted(0), 0);
        assert_eq!(left.use_min_q_index, vk::FALSE);
    }

    #[test]
    fn only_a_quality_level_the_driver_counts_is_asked() {
        let highest = Settings {
            quality_level: 6,
            ..Settings::STREAM
        };
        assert_eq!(highest.level(7), 6);
        assert_eq!(highest.level(5), 4);
        assert_eq!(highest.level(1), 0);
        assert_eq!(highest.level(0), 0);
    }

    #[test]
    fn only_a_rate_control_mode_the_driver_has_is_asked() {
        let stream = Settings::STREAM;
        assert_eq!(stream.mode(Mode::CBR), Mode::CBR);
        assert_eq!(stream.mode(Mode::DISABLED), Mode::DEFAULT);
        let constant = Settings {
            vbr: false,
            ..stream
        };
        assert_eq!(constant.mode(Mode::CBR | Mode::VBR), Mode::CBR);
        assert_eq!(constant.mode(Mode::VBR), Mode::VBR);
    }
}
