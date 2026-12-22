use std::cell::Cell;

use pipewire::spa::sys;

use super::*;
use crate::{
    frame::{DRM_FORMAT_NV12, DRM_FORMAT_XRGB8888},
    linux::screencast::output::{Hdr, Kind},
};

fn format(fourcc: u32, said: Said) -> Format {
    Format {
        fourcc,
        width: 3440,
        height: 1440,
        modifier: Some(0),
        said,
    }
}

fn screen() -> Source {
    Source {
        kind: Some(Kind::Monitor),
        name: Some("DP-2".to_owned()),
        ..Source::default()
    }
}

fn hdr_output() -> Vec<Output> {
    vec![Output {
        name: Some("DP-2".to_owned()),
        hdr: Some(Hdr {
            wide: true,
            peak_nits: Some(465),
        }),
        ..Output::default()
    }]
}

/// What `describe` makes of `format`, and whether it asked the compositor.
fn described(
    format: Format,
    source: Option<&Source>,
    outputs: Result<Vec<Output>>,
) -> (Color, bool) {
    let asked = Cell::new(false);
    let color = describe(&format, source, || {
        asked.set(true);
        outputs
    });
    (color, asked.get())
}

#[test]
fn an_unlabelled_ten_bit_screen_in_hdr_is_pq() {
    let format = format(DRM_FORMAT_XRGB2101010, Said::default());
    let (color, asked) = described(format, Some(&screen()), Ok(hdr_output()));
    assert_eq!(color, Color::pq(Some(465)));
    assert!(asked);
}

#[test]
fn an_output_not_known_to_be_hdr_is_sdr() {
    let sdr = vec![Output {
        name: Some("DP-2".to_owned()),
        ..Output::default()
    }];
    for outputs in [Ok(sdr), Ok(Vec::new()), Err(anyhow!("no compositor"))] {
        let format = format(DRM_FORMAT_XRGB2101010, Said::default());
        let (color, _) = described(format, Some(&screen()), outputs);
        assert_eq!(color, Color::SRGB);
    }
}

/// What a compositor converts to SDR itself, a camera, shared memory and a
/// node with nothing picked are never asked about.
#[test]
fn only_a_screens_ten_bit_dmabuf_is_guessed() {
    let mut memory = format(DRM_FORMAT_XRGB2101010, Said::default());
    memory.modifier = None;
    for (format, source, color) in [
        (
            format(DRM_FORMAT_XRGB8888, Said::default()),
            Some(screen()),
            Color::SRGB,
        ),
        (
            format(DRM_FORMAT_NV12, Said::default()),
            Some(screen()),
            Color::BT601,
        ),
        (memory, Some(screen()), Color::SRGB),
        (
            format(DRM_FORMAT_XRGB2101010, Said::default()),
            None,
            Color::SRGB,
        ),
    ] {
        let (found, asked) = described(format, source.as_ref(), Ok(hdr_output()));
        assert_eq!((found, asked), (color, false), "{format:?}");
    }
}

#[test]
fn what_the_producer_says_wins() {
    let said = |transfer, primaries| Said {
        transfer: Some(transfer),
        primaries: Some(primaries),
    };
    let pq = said(
        sys::SPA_VIDEO_TRANSFER_SMPTE2084,
        sys::SPA_VIDEO_COLOR_PRIMARIES_BT2020,
    );
    for fourcc in [DRM_FORMAT_XRGB2101010, DRM_FORMAT_XRGB8888] {
        let (color, asked) = described(format(fourcc, pq), None, Ok(Vec::new()));
        assert_eq!((color, asked), (Color::pq(None), false));
    }
    let sdr = said(
        sys::SPA_VIDEO_TRANSFER_SRGB,
        sys::SPA_VIDEO_COLOR_PRIMARIES_BT709,
    );
    let format = format(DRM_FORMAT_XRGB2101010, sdr);
    let (color, asked) = described(format, Some(&screen()), Ok(hdr_output()));
    assert_eq!((color, asked), (Color::SRGB, false));
}
