//! Which screen a capture shares, and whether that screen shows HDR: what
//! the portal said of the pick, matched against the compositor's outputs
//! ([`super::wayland`]).

/// What the portal said of what was picked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Source {
    pub kind: Option<Kind>,
    /// The output's name, from the portals that send it as the stream's
    /// `mapping_id` (wlroots' and Hyprland's).
    pub name: Option<String>,
    /// Where it lies and how large it is, in the compositor's space.
    pub position: Option<(i32, i32)>,
    pub size: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Monitor,
    /// A window or a virtual screen: its pictures are its own, not an
    /// output's, so no output says what they are.
    Other,
}

/// What an HDR output shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Hdr {
    /// BT.2020's primaries, as HDR outputs use unless they say sRGB's.
    pub wide: bool,
    /// The brightest the output shows, in cd/m².
    pub peak_nits: Option<u16>,
}

/// One of the compositor's outputs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Output {
    pub name: Option<String>,
    pub position: Option<(i32, i32)>,
    /// Its size in the compositor's space.
    pub size: Option<(i32, i32)>,
    /// The pixels of its current mode, before any rotation.
    pub mode: Option<(u32, u32)>,
    /// `None` for SDR, or where the compositor doesn't say.
    pub hdr: Option<Hdr>,
}

/// The HDR of the screen `source` shares in pictures of `captured` pixels,
/// or why it counts as SDR: it counts as HDR only where the output is known
/// to be, never on a guess between outputs that differ.
pub(crate) fn shared_hdr(
    outputs: &[Output],
    source: &Source,
    captured: (u32, u32),
) -> Result<Hdr, &'static str> {
    if source.kind != Some(Kind::Monitor) {
        return Err("what's shared isn't known to be a whole screen");
    }
    let only = |matches: &dyn Fn(&Output) -> bool| {
        let mut found = outputs.iter().filter(|output| matches(output));
        found.next().filter(|_| found.next().is_none())
    };
    let named = source
        .name
        .as_ref()
        .and_then(|name| only(&|output| output.name.as_ref() == Some(name)));
    let placed = || {
        let (position, size) = (source.position?, source.size?);
        only(&|output| output.position == Some(position) && output.size == Some(size))
    };
    if let Some(output) = named.or_else(placed) {
        return output.hdr.ok_or("its output shows SDR, or doesn't say");
    }
    // By its pixels: every output that could be it must show HDR.
    let (width, height) = captured;
    let sized: Vec<_> = outputs
        .iter()
        .filter(|output| {
            output.mode == Some((width, height)) || output.mode == Some((height, width))
        })
        .collect();
    let Some(first) = sized.first() else {
        return Err("no output is known to be the one shared");
    };
    let hdr: Vec<_> = sized.iter().filter_map(|output| output.hdr).collect();
    if hdr.len() != sized.len() {
        return Err("an output it may be shows SDR, or doesn't say");
    }
    Ok(Hdr {
        wide: first.hdr.is_some_and(|hdr| hdr.wide),
        peak_nits: hdr.iter().filter_map(|hdr| hdr.peak_nits).max(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HDR: Hdr = Hdr {
        wide: true,
        peak_nits: Some(465),
    };

    fn output(name: &str, x: i32, mode: (u32, u32), hdr: Option<Hdr>) -> Output {
        Output {
            name: Some(name.to_owned()),
            position: Some((x, 0)),
            size: Some((mode.0 as i32, mode.1 as i32)),
            mode: Some(mode),
            hdr,
        }
    }

    fn desk() -> Vec<Output> {
        vec![
            output("DP-1", 0, (2560, 1440), None),
            output("DP-2", 2560, (3440, 1440), Some(HDR)),
            output("DP-3", 6000, (2560, 1440), Some(HDR)),
        ]
    }

    fn monitor() -> Source {
        Source {
            kind: Some(Kind::Monitor),
            ..Source::default()
        }
    }

    #[test]
    fn the_named_output_decides() {
        let named = |name: &str| Source {
            name: Some(name.to_owned()),
            // Hyprland's portal says 0, 0 for every screen.
            position: Some((0, 0)),
            size: Some((2560, 1440)),
            ..monitor()
        };
        assert_eq!(shared_hdr(&desk(), &named("DP-2"), (3440, 1440)), Ok(HDR));
        assert!(shared_hdr(&desk(), &named("DP-1"), (2560, 1440)).is_err());
    }

    #[test]
    fn a_place_and_size_decide_without_a_name() {
        let at = |x, size| Source {
            position: Some((x, 0)),
            size: Some(size),
            name: Some("a portal's own id".to_owned()),
            ..monitor()
        };
        assert_eq!(
            shared_hdr(&desk(), &at(6000, (2560, 1440)), (2560, 1440)),
            Ok(HDR)
        );
        assert!(shared_hdr(&desk(), &at(0, (2560, 1440)), (2560, 1440)).is_err());
    }

    #[test]
    fn pixels_decide_only_when_every_fitting_output_agrees() {
        assert_eq!(shared_hdr(&desk(), &monitor(), (3440, 1440)), Ok(HDR));
        // Rotated a quarter turn.
        assert_eq!(shared_hdr(&desk(), &monitor(), (1440, 3440)), Ok(HDR));
        // One of the two 2560x1440 screens shows SDR.
        assert!(shared_hdr(&desk(), &monitor(), (2560, 1440)).is_err());
        assert!(shared_hdr(&desk(), &monitor(), (1280, 720)).is_err());
        assert!(shared_hdr(&[], &monitor(), (3440, 1440)).is_err());
    }

    #[test]
    fn a_window_or_an_unknown_pick_is_sdr() {
        for kind in [None, Some(Kind::Other)] {
            let source = Source {
                kind,
                name: Some("DP-2".to_owned()),
                ..Source::default()
            };
            assert!(shared_hdr(&desk(), &source, (3440, 1440)).is_err());
        }
    }
}
