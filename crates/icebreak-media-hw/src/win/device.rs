//! A Direct3D 11 device that decodes video, on one adapter.

use std::sync::atomic::{AtomicU32, Ordering};

use anyhow::{Context, Result};
use windows::{
    Win32::{
        Foundation::{HMODULE, LUID},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1},
            Direct3D11::{
                D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
                ID3D11Device, ID3D11DeviceContext,
            },
            Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory4},
        },
    },
    core::Interface,
};

pub struct Device {
    pub(super) device: ID3D11Device,
    pub(super) context: ID3D11DeviceContext,
    luid: (i32, u32),
    name: String,
    /// Tells a device from the one before it.
    pub(super) number: u32,
}

impl Device {
    /// A device on the adapter of LUID `luid`, the one the window draws on.
    pub fn on(luid: (i32, u32)) -> Result<Self> {
        static MADE: AtomicU32 = AtomicU32::new(0);
        // SAFETY: makes a factory and asks it for the adapter.
        let factory: IDXGIFactory4 = unsafe { CreateDXGIFactory1() }.context("no DXGI factory")?;
        let wanted = LUID {
            HighPart: luid.0,
            LowPart: luid.1,
        };
        // SAFETY: as above.
        let adapter: IDXGIAdapter1 = unsafe { factory.EnumAdapterByLuid(wanted) }
            .context("the window's graphics adapter is gone")?;
        let (mut device, mut context) = (None, None);
        // SAFETY: the adapter is live; with one, the driver type is unknown.
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .context("no Direct3D 11 video device on the window's adapter")?;
        // SAFETY: a live adapter.
        let name = unsafe { adapter.cast::<IDXGIAdapter1>()?.GetDesc1() }
            .map(|description| {
                let end = description.Description.iter().position(|&c| c == 0);
                let end = end.unwrap_or(description.Description.len());
                String::from_utf16_lossy(&description.Description[..end])
            })
            .unwrap_or_default();
        Ok(Self {
            device: device.context("no Direct3D 11 device")?,
            context: context.context("no Direct3D 11 context")?,
            luid,
            name,
            number: MADE.fetch_add(1, Ordering::Relaxed),
        })
    }

    pub fn luid(&self) -> (i32, u32) {
        self.luid
    }

    /// The adapter's name, such as `NVIDIA GeForce RTX 3060`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the driver reset or the adapter went: nothing made on this
    /// device works any more.
    pub fn lost(&self) -> bool {
        // SAFETY: a live device.
        unsafe { self.device.GetDeviceRemovedReason() }.is_err()
    }
}
