//! The query against a compositor in this process, which answers as one
//! with an HDR screen beside an SDR one does.

use std::{
    os::unix::net::UnixStream,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

use wayland_protocols::{
    wp::color_management::v1::server::{
        wp_color_management_output_v1::{self, WpColorManagementOutputV1},
        wp_color_manager_v1::{self, Primaries, TransferFunction, WpColorManagerV1},
        wp_image_description_info_v1::WpImageDescriptionInfoV1,
        wp_image_description_v1::{self, WpImageDescriptionV1},
    },
    xdg::xdg_output::zv1::server::{
        zxdg_output_manager_v1::{self, ZxdgOutputManagerV1},
        zxdg_output_v1::ZxdgOutputV1,
    },
};
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
    protocol::wl_output::{self, WlOutput},
};

use super::*;

/// The screens: the second is in HDR.
const SCREENS: [(&str, i32, (i32, i32)); 2] =
    [("DP-1", 0, (2560, 1440)), ("DP-2", 2560, (3440, 1440))];

/// The compositor's state: the descriptions asked about, answered after the
/// request that made each, since `done` destroys it.
#[derive(Default)]
struct Compositor {
    asked: Vec<(WpImageDescriptionInfoV1, usize)>,
}

impl Compositor {
    fn answer(&mut self) {
        for (info, index) in self.asked.drain(..) {
            if index == 1 {
                info.tf_named(TransferFunction::St2084Pq);
                info.primaries_named(Primaries::Bt2020);
                info.luminances(50, 10_000, 203);
                info.target_luminance(50, 465);
            } else {
                info.tf_named(TransferFunction::Gamma22);
                info.primaries_named(Primaries::Srgb);
                info.luminances(2000, 80, 80);
            }
            info.done();
        }
    }
}

/// A running compositor, and the connection to it.
struct Running {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Starts one, with colour management if `colours`.
fn compositor(colours: bool) -> (Running, Connection) {
    let mut display = Display::<Compositor>::new().unwrap();
    let mut handle = display.handle();
    for index in 0..SCREENS.len() {
        handle.create_global::<Compositor, WlOutput, usize>(4, index);
    }
    handle.create_global::<Compositor, ZxdgOutputManagerV1, ()>(3, ());
    if colours {
        handle.create_global::<Compositor, WpColorManagerV1, ()>(1, ());
    }
    let (client, server) = UnixStream::pair().unwrap();
    handle.insert_client(server, Arc::new(())).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let thread = std::thread::spawn({
        let stop = stop.clone();
        move || {
            let mut state = Compositor::default();
            while !stop.load(Ordering::Relaxed) {
                display.dispatch_clients(&mut state).unwrap();
                state.answer();
                display.flush_clients().unwrap();
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    });
    let running = Running {
        stop,
        thread: Some(thread),
    };
    (running, Connection::from_socket(client).unwrap())
}

impl GlobalDispatch<WlOutput, usize> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<WlOutput>,
        &index: &usize,
        init: &mut DataInit<'_, Self>,
    ) {
        let output = init.init(resource, index);
        let (name, _, (width, height)) = SCREENS[index];
        output.name(name.to_owned());
        output.mode(wl_output::Mode::Current, width, height, 60_000);
        output.done();
    }
}

impl GlobalDispatch<ZxdgOutputManagerV1, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<ZxdgOutputManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(resource, ());
    }
}

impl GlobalDispatch<WpColorManagerV1, ()> for Compositor {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<WpColorManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(resource, ());
    }
}

impl Dispatch<WlOutput, usize> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WlOutput,
        _: wl_output::Request,
        _: &usize,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<ZxdgOutputManagerV1, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZxdgOutputManagerV1,
        request: zxdg_output_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let zxdg_output_manager_v1::Request::GetXdgOutput { id, output } = request {
            let index = *output.data::<usize>().unwrap();
            let (_, x, (width, height)) = SCREENS[index];
            let place = init.init(id, index);
            place.logical_position(x, 0);
            place.logical_size(width, height);
            place.done();
        }
    }
}

impl Dispatch<ZxdgOutputV1, usize> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &ZxdgOutputV1,
        _: <ZxdgOutputV1 as Resource>::Request,
        _: &usize,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

impl Dispatch<WpColorManagerV1, ()> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WpColorManagerV1,
        request: wp_color_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wp_color_manager_v1::Request::GetOutput { id, output } = request {
            init.init(id, *output.data::<usize>().unwrap());
        }
    }
}

impl Dispatch<WpColorManagementOutputV1, usize> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WpColorManagementOutputV1,
        request: wp_color_management_output_v1::Request,
        &index: &usize,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wp_color_management_output_v1::Request::GetImageDescription { image_description } =
            request
        {
            init.init(image_description, index).ready(1);
        }
    }
}

impl Dispatch<WpImageDescriptionV1, usize> for Compositor {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &WpImageDescriptionV1,
        request: wp_image_description_v1::Request,
        &index: &usize,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wp_image_description_v1::Request::GetInformation { information } = request {
            state.asked.push((init.init(information, index), index));
        }
    }
}

impl Dispatch<WpImageDescriptionInfoV1, usize> for Compositor {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WpImageDescriptionInfoV1,
        _: <WpImageDescriptionInfoV1 as Resource>::Request,
        _: &usize,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

fn screen(index: usize, hdr: Option<Hdr>) -> Output {
    let (name, x, (width, height)) = SCREENS[index];
    Output {
        name: Some(name.to_owned()),
        position: Some((x, 0)),
        size: Some((width, height)),
        mode: Some((width as u32, height as u32)),
        hdr,
    }
}

#[test]
fn reads_each_outputs_place_mode_and_hdr() {
    let (_running, connection) = compositor(true);
    let hdr = Hdr {
        wide: true,
        peak_nits: Some(465),
    };
    assert_eq!(
        outputs_of(connection).unwrap(),
        [screen(0, None), screen(1, Some(hdr))]
    );
}

/// As Wayfire sends today: no `wp_color_manager_v1` at all.
#[test]
fn a_compositor_without_colour_management_is_sdr() {
    let (_running, connection) = compositor(false);
    assert_eq!(
        outputs_of(connection).unwrap(),
        [screen(0, None), screen(1, None)]
    );
}
