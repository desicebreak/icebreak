//! Which monitor a share shows, whether it shows HDR, and what it calls
//! white for SDR content, as DXGI and Windows' display configuration say.

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Devices::Display::{
            DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
            DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_HEADER,
            DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SDR_WHITE_LEVEL,
            DISPLAYCONFIG_SOURCE_DEVICE_NAME, DisplayConfigGetDeviceInfo,
            GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
        },
        Graphics::{
            Dxgi::{
                Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, CreateDXGIFactory1,
                IDXGIFactory1, IDXGIOutput6,
            },
            Gdi::{
                DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICEW, EnumDisplayDevicesW, GetMonitorInfoW,
                HMONITOR, MONITORINFO, MONITORINFOEXW,
            },
        },
    },
    core::{Interface, PCWSTR},
};
use windows_capture::{monitor::Monitor, window::Window};

use super::curve;

/// The monitor libwebrtc lists as `id`, the index Windows' `EnumDisplayDevices`
/// gives it, or its handle, as some of libwebrtc's capturers use.
pub(super) fn monitor(id: u64) -> Result<Monitor> {
    let listed = Monitor::enumerate().context("listing the monitors")?;
    let mut device = DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    // SAFETY: `device` holds its own size, which Windows writes no further
    // than.
    let named = u32::try_from(id).ok().filter(|&index| unsafe {
        EnumDisplayDevicesW(PCWSTR::null(), index, &mut device, 0).as_bool()
    });
    if named.is_some() && device.StateFlags.contains(DISPLAY_DEVICE_ACTIVE) {
        let name = text(&device.DeviceName);
        if let Some(found) = listed
            .iter()
            .find(|monitor| monitor.device_name().is_ok_and(|found| found == name))
        {
            return Ok(*found);
        }
    }
    listed
        .into_iter()
        .find(|monitor| monitor.as_raw_hmonitor() as u64 == id)
        .context("no monitor goes by the screen's id")
}

/// The monitor showing most of `window`.
pub(super) fn monitor_of(window: Window) -> Result<Monitor> {
    window.monitor().context("the window is on no monitor")
}

/// How the picture of a monitor is to be taken: none for SDR, or an HDR
/// screen's. An error when it shows HDR but Windows won't say what it calls
/// white, which would send it too bright.
pub(super) fn hdr(monitor: Monitor) -> Result<Option<curve::Hdr>> {
    let hmonitor = HMONITOR(monitor.as_raw_hmonitor());
    let Some(peak_nits) = hdr_peak(hmonitor)? else {
        return Ok(None);
    };
    let level = sdr_white_level(hmonitor)?;
    match curve::hdr(level, peak_nits) {
        Some(screen) => Ok(Some(screen)),
        None => bail!("Windows gave no SDR white for the HDR screen"),
    }
}

/// The brightest the monitor's output shows, in nits (0 where it doesn't
/// say), while it's in HDR (PQ, BT.2020); none while it isn't.
fn hdr_peak(monitor: HMONITOR) -> Result<Option<f32>> {
    // SAFETY: COM calls on interfaces they return, which release themselves.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().context("DXGI")?;
        for adapter in (0..).map_while(|index| factory.EnumAdapters1(index).ok()) {
            for output in (0..).map_while(|index| adapter.EnumOutputs(index).ok()) {
                if output.GetDesc().context("an output")?.Monitor != monitor {
                    continue;
                }
                let output: IDXGIOutput6 = output.cast().context("IDXGIOutput6")?;
                let desc = output.GetDesc1().context("the output's colour space")?;
                let hdr = desc.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
                return Ok(hdr.then_some(desc.MaxLuminance));
            }
        }
    }
    bail!("DXGI lists no output for the monitor")
}

/// `DISPLAYCONFIG_SDR_WHITE_LEVEL` of the screen showing `monitor`: matched
/// by GDI name against the sources of the active paths, then asked of that
/// path's target, the only one that answers right.
fn sdr_white_level(monitor: HMONITOR) -> Result<u32> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: cbSize says the structure is the extended one, whose first
    // field is the plain one.
    if !unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) }.as_bool() {
        bail!("Windows doesn't describe the monitor");
    }
    let name = text(&info.szDevice);
    let (mut paths, mut modes) = (0, 0);
    // SAFETY: each call writes the counts and arrays it's given, sized as the
    // first says.
    unsafe {
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes)
            .ok()
            .context("counting the display paths")?;
        let mut path_list = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mode_list = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            path_list.as_mut_ptr(),
            &mut modes,
            mode_list.as_mut_ptr(),
            None,
        )
        .ok()
        .context("listing the display paths")?;
        for path in &path_list[..paths as usize] {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: path.sourceInfo.adapterId,
                    id: path.sourceInfo.id,
                },
                ..Default::default()
            };
            // The whole structure, which Windows writes past the header of.
            let asked = (&raw mut source).cast::<DISPLAYCONFIG_DEVICE_INFO_HEADER>();
            if DisplayConfigGetDeviceInfo(asked) != 0 || text(&source.viewGdiDeviceName) != name {
                continue;
            }
            let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
                    size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                ..Default::default()
            };
            let asked = DisplayConfigGetDeviceInfo(
                (&raw mut white).cast::<DISPLAYCONFIG_DEVICE_INFO_HEADER>(),
            );
            if asked != 0 {
                bail!("Windows gave no SDR white level ({asked})");
            }
            return Ok(white.SDRWhiteLevel);
        }
    }
    bail!("no display path shows the monitor")
}

/// A name Windows gives in UTF-16, up to its NUL.
fn text(wide: &[u16]) -> String {
    let end = wide
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}
