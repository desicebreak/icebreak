//! A screen or window captured by Windows Graphics Capture, through the
//! `windows-capture` crate: each picture is copied, on the GPU, into a texture
//! the share loop reads when its next frame is due.

use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use anyhow::{Context as _, Result, anyhow, bail};
use windows::{
    Win32::Graphics::{
        Direct3D11::{
            D3D11_BIND_SHADER_RESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Device,
            ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
        },
        Dxgi::{Common::DXGI_SAMPLE_DESC, IDXGIDevice},
    },
    core::Interface,
};
use windows_capture::{
    capture::{CaptureControl, Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::{GraphicsCaptureApi, InternalCaptureControl},
    monitor::Monitor,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        GraphicsCaptureItemType, MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
    window::Window,
};

/// What a capture thread has to hand over.
#[derive(Default)]
pub(super) struct Latest {
    /// The capture's device, which the converter and the encoder share.
    pub(super) device: Option<(ID3D11Device, ID3D11DeviceContext)>,
    /// The newest picture, its size, and a count of the pictures so far.
    pub(super) texture: Option<ID3D11Texture2D>,
    pub(super) size: (u32, u32),
    format: i32,
    pub(super) serial: u64,
    /// The window closed or the monitor went away.
    pub(super) closed: bool,
    pub(super) failed: Option<String>,
}

// SAFETY: a D3D11 device is free-threaded, its immediate context is told to
// serialize calls (ID3D11Multithread), and the texture is touched only with
// this held.
unsafe impl Send for Latest {}

type Shared = Arc<Mutex<Latest>>;

struct Handler(Shared);

fn lock(shared: &Shared) -> MutexGuard<'_, Latest> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl GraphicsCaptureApiHandler for Handler {
    type Flags = Shared;
    type Error = anyhow::Error;

    fn new(context: Context<Self::Flags>) -> Result<Self> {
        let protect: ID3D11Multithread = context
            .device_context
            .cast()
            .context("the device context takes one thread only")?;
        // SAFETY: a setting of the context just made.
        let _ = unsafe { protect.SetMultithreadProtected(true) };
        tracing::info!(adapter = %adapter(&context.device), "capturing on the graphics card");
        lock(&context.flags).device = Some((context.device, context.device_context));
        Ok(Self(context.flags))
    }

    fn on_frame_arrived(&mut self, frame: &mut Frame<'_>, _: InternalCaptureControl) -> Result<()> {
        let mut latest = lock(&self.0);
        if let Err(error) = keep(&mut latest, frame) {
            latest.failed = Some(format!("{error:#}"));
            return Err(error);
        }
        Ok(())
    }

    fn on_closed(&mut self) -> Result<()> {
        lock(&self.0).closed = true;
        Ok(())
    }
}

/// Copies `frame` into the texture kept, making it anew when the size or
/// format changed.
fn keep(latest: &mut Latest, frame: &Frame<'_>) -> Result<()> {
    let desc = frame.desc();
    let size = (desc.Width, desc.Height);
    let Some((device, context)) = &latest.device else {
        bail!("a picture before the device");
    };
    if latest.texture.is_none() || latest.size != size || latest.format != desc.Format.0 {
        let kept = D3D11_TEXTURE2D_DESC {
            Width: desc.Width,
            Height: desc.Height,
            MipLevels: 1,
            ArraySize: 1,
            Format: desc.Format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: the description is whole, and the texture starts empty.
        unsafe { device.CreateTexture2D(&kept, None, Some(&mut texture)) }
            .context("a texture for the captured picture")?;
        latest.texture = texture;
        latest.size = size;
        latest.format = desc.Format.0;
    }
    let texture = latest.texture.as_ref().context("no texture")?;
    // SAFETY: both textures are this device's, of one size and format.
    unsafe { context.CopyResource(texture, frame.as_raw_texture()) };
    latest.serial += 1;
    Ok(())
}

/// The graphics card `device` draws on, for the log and the Stream tab.
pub(super) fn adapter(device: &ID3D11Device) -> String {
    let name = || -> windows::core::Result<String> {
        let device: IDXGIDevice = device.cast()?;
        // SAFETY: COM calls on interfaces they return.
        let desc = unsafe { device.GetAdapter()?.GetDesc()? };
        let end = desc
            .Description
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(desc.Description.len());
        Ok(String::from_utf16_lossy(&desc.Description[..end]))
    };
    name().unwrap_or_else(|error| format!("unknown ({error})"))
}

/// What to capture.
#[derive(Clone, Copy)]
pub(super) enum Item {
    Screen(Monitor),
    Window(Window),
}

/// A running capture; dropping it stops it.
pub(super) struct Capture {
    control: Option<CaptureControl<Handler, anyhow::Error>>,
    latest: Shared,
}

impl Capture {
    /// Captures `item`: in 16-bit float (scRGB) from an HDR screen, else in
    /// BGRA8.
    pub(super) fn start(item: Item, hdr: bool, cursor: bool, fps: u32) -> Result<Self> {
        let cursor = if GraphicsCaptureApi::is_cursor_settings_supported()? {
            if cursor {
                CursorCaptureSettings::WithCursor
            } else {
                CursorCaptureSettings::WithoutCursor
            }
        } else if cursor {
            CursorCaptureSettings::Default
        } else {
            bail!("this Windows can't leave the pointer out of a capture");
        };
        let color = if hdr {
            ColorFormat::Rgba16F
        } else {
            ColorFormat::Bgra8
        };
        // Pictures no faster than about twice what's sent, so that a screen
        // at 240 Hz doesn't copy four for each.
        let interval = if GraphicsCaptureApi::is_minimum_update_interval_supported()? {
            MinimumUpdateIntervalSettings::Custom(Duration::from_secs(1) / (fps.max(1) * 2))
        } else {
            MinimumUpdateIntervalSettings::Default
        };
        // Windows 11 draws a yellow border around what's captured unless
        // told not to; where telling it fails, the border stays.
        let borders: &[DrawBorderSettings] = if GraphicsCaptureApi::is_border_settings_supported()?
        {
            &[
                DrawBorderSettings::WithoutBorder,
                DrawBorderSettings::Default,
            ]
        } else {
            &[DrawBorderSettings::Default]
        };
        let mut failed = None;
        for &border in borders {
            let latest = Shared::default();
            let how = How {
                cursor,
                border,
                interval,
                color,
                latest: latest.clone(),
            };
            let started = match item {
                Item::Screen(monitor) => how.start(monitor),
                Item::Window(window) => how.start(window),
            };
            match started {
                Ok(control) => {
                    return Ok(Self {
                        control: Some(control),
                        latest,
                    });
                }
                Err(error) => {
                    tracing::debug!(%error, ?border, "Windows Graphics Capture did not start");
                    failed = Some(error);
                }
            }
        }
        Err(failed.unwrap_or_else(|| anyhow!("no way to start it")))
            .context("Windows Graphics Capture did not start")
    }

    pub(super) fn latest(&self) -> MutexGuard<'_, Latest> {
        lock(&self.latest)
    }

    /// Whether the capture thread ended on its own.
    pub(super) fn ended(&self) -> bool {
        self.control
            .as_ref()
            .is_none_or(CaptureControl::is_finished)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(control) = self.control.take()
            && let Err(error) = control.stop()
        {
            tracing::debug!(%error, "stopping the capture");
        }
    }
}

struct How {
    cursor: CursorCaptureSettings,
    border: DrawBorderSettings,
    interval: MinimumUpdateIntervalSettings,
    color: ColorFormat,
    latest: Shared,
}

impl How {
    fn start<T>(self, item: T) -> Result<CaptureControl<Handler, anyhow::Error>>
    where
        T: TryInto<GraphicsCaptureItemType> + Send + 'static,
    {
        let settings = Settings::new(
            item,
            self.cursor,
            self.border,
            SecondaryWindowSettings::Default,
            self.interval,
            DirtyRegionSettings::Default,
            self.color,
            self.latest,
        );
        Ok(Handler::start_free_threaded(settings)?)
    }
}
