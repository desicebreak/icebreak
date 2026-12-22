//! Asks the Wayland compositor what each of its outputs shows: where it
//! lies, its mode, and, through `wp_color_management_v1`, whether it is in
//! HDR. It asks and leaves; nothing is set. A compositor without colour
//! management says nothing, which counts as SDR.

use anyhow::{Context as _, Result};
use wayland_client::{
    Connection, Dispatch, QueueHandle, WEnum, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_output, wl_registry},
};
use wayland_protocols::{
    wp::color_management::v1::client::{
        wp_color_management_output_v1::WpColorManagementOutputV1,
        wp_color_manager_v1::{Primaries, TransferFunction, WpColorManagerV1},
        wp_image_description_info_v1::{self, WpImageDescriptionInfoV1},
        wp_image_description_v1::{self, WpImageDescriptionV1},
    },
    xdg::xdg_output::zv1::client::{
        zxdg_output_manager_v1::ZxdgOutputManagerV1,
        zxdg_output_v1::{self, ZxdgOutputV1},
    },
};

use super::output::{Hdr, Output};

/// What the compositor's description of one output said.
#[derive(Default)]
struct Found {
    output: Output,
    pq: bool,
    srgb_primaries: bool,
    max_cll: Option<u32>,
    target_max: Option<u32>,
    max: Option<u32>,
    described: bool,
}

#[derive(Default)]
struct State {
    found: Vec<Found>,
}

/// The outputs of the compositor this session runs on.
pub(crate) fn outputs() -> Result<Vec<Output>> {
    outputs_of(Connection::connect_to_env().context("no Wayland compositor")?)
}

/// The outputs of the compositor `connection` talks to.
pub(crate) fn outputs_of(connection: Connection) -> Result<Vec<Output>> {
    let (globals, mut queue) = registry_queue_init::<State>(&connection)?;
    let handle = queue.handle();
    let mut state = State::default();
    let places: Option<ZxdgOutputManagerV1> = globals.bind(&handle, 1..=3, ()).ok();
    // Version 1, whose descriptions answer `ready`.
    let colours: Option<WpColorManagerV1> = globals.bind(&handle, 1..=1, ()).ok();
    for global in globals.contents().clone_list() {
        if global.interface != "wl_output" {
            continue;
        }
        let index = state.found.len();
        state.found.push(Found::default());
        let output: wl_output::WlOutput =
            globals
                .registry()
                .bind(global.name, global.version.min(4), &handle, index);
        if let Some(places) = &places {
            places.get_xdg_output(&output, &handle, index);
        }
        if let Some(colours) = &colours {
            colours
                .get_output(&output, &handle, ())
                .get_image_description(&handle, index);
        }
    }
    // The outputs and their descriptions, then what each description holds.
    for _ in 0..2 {
        queue.roundtrip(&mut state)?;
    }
    Ok(state
        .found
        .into_iter()
        .map(|found| {
            let peak = found.max_cll.or(found.target_max).or(found.max);
            Output {
                hdr: (found.described && found.pq).then(|| Hdr {
                    wide: !found.srgb_primaries,
                    peak_nits: peak
                        .filter(|&peak| peak > 0)
                        .map(|peak| u16::try_from(peak).unwrap_or(u16::MAX)),
                }),
                ..found.output
            }
        })
        .collect())
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, usize> for State {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        &index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let output = &mut state.found[index].output;
        match event {
            wl_output::Event::Name { name } => output.name = Some(name),
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) => {
                output.mode = u32::try_from(width).ok().zip(u32::try_from(height).ok());
            }
            _ => {}
        }
    }
}

impl Dispatch<ZxdgOutputV1, usize> for State {
    fn event(
        state: &mut Self,
        _: &ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        &index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let output = &mut state.found[index].output;
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => output.position = Some((x, y)),
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                output.size = Some((width, height));
            }
            _ => {}
        }
    }
}

impl Dispatch<WpImageDescriptionV1, usize> for State {
    fn event(
        _: &mut Self,
        description: &WpImageDescriptionV1,
        event: wp_image_description_v1::Event,
        &index: &usize,
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wp_image_description_v1::Event::Ready { .. } = event {
            description.get_information(handle, index);
        }
    }
}

impl Dispatch<WpImageDescriptionInfoV1, usize> for State {
    fn event(
        state: &mut Self,
        _: &WpImageDescriptionInfoV1,
        event: wp_image_description_info_v1::Event,
        &index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use wp_image_description_info_v1::Event;
        let found = &mut state.found[index];
        match event {
            Event::TfNamed { tf } => {
                found.pq = tf == WEnum::Value(TransferFunction::St2084Pq);
            }
            Event::PrimariesNamed { primaries } => {
                found.srgb_primaries = primaries == WEnum::Value(Primaries::Srgb);
            }
            Event::Luminances { max_lum, .. } => found.max = Some(max_lum),
            Event::TargetLuminance { max_lum, .. } => found.target_max = Some(max_lum),
            Event::TargetMaxCll { max_cll } => found.max_cll = Some(max_cll),
            Event::Done => found.described = true,
            _ => {}
        }
    }
}

delegate_noop!(State: ignore WpColorManagerV1);
delegate_noop!(State: ignore WpColorManagementOutputV1);
delegate_noop!(State: ZxdgOutputManagerV1);

#[cfg(test)]
#[path = "wayland_tests.rs"]
mod tests;
