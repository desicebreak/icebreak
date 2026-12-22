//! The worker's end: each picture it shows is copied, on the GPU, into a
//! shared texture of its own, which the window reads. A copy is finished
//! before its picture is handed over, so the window never waits on this
//! process and never reads a picture half written.

use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use windows::{
    Win32::{
        Foundation::{CloseHandle, GENERIC_ALL, HANDLE, WAIT_OBJECT_0},
        Graphics::{
            Direct3D11::{
                D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_FENCE_FLAG_NONE,
                D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE,
                D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Device5, ID3D11DeviceContext4,
                ID3D11Fence, ID3D11Texture2D,
            },
            Dxgi::{
                Common::{DXGI_FORMAT_NV12, DXGI_FORMAT_P010, DXGI_SAMPLE_DESC},
                IDXGIResource1,
            },
        },
        System::Threading::{CreateEventW, WaitForSingleObject},
    },
    core::{HSTRING, Interface},
};

use super::{D3d11Frame, Device, mapping::Mapping, texture_name};
use crate::slots::{Described, SLOTS};

/// How long a picture the window hasn't taken means it isn't on screen, as
/// for the pictures in shared memory and on Linux.
const UNSEEN_AFTER: Duration = Duration::from_millis(250);
/// The longest a copy between two textures may take before the device is
/// taken for hung.
const COPY_WAIT_MS: u32 = 1000;

pub struct Sender {
    mapping: Mapping,
    /// What belongs to one device.
    copier: Option<Copier>,
    /// When it handed over the first picture the window hasn't taken since,
    /// or the last one it did.
    written: Option<Instant>,
}

struct Copier {
    device: u32,
    context: ID3D11DeviceContext4,
    fence: ID3D11Fence,
    done: Handle,
    copies: u64,
    textures: [Option<Shared>; SLOTS],
}

/// A shared texture, and the handle that keeps its name.
struct Shared {
    texture: ID3D11Texture2D,
    _name: Handle,
    number: u32,
    size: (u32, u32, bool),
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle this code made and closes once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Sender {
    /// Sends into the memory the window made under `name`.
    pub fn open(name: &str) -> Result<Self> {
        Ok(Self {
            mapping: Mapping::open(name)?,
            copier: None,
            written: None,
        })
    }

    /// The adapter the window draws on now, once it has said.
    pub fn adapter(&self) -> Option<(i32, u32)> {
        self.mapping.slots().adapter()
    }

    /// Whether the window has left the last picture untaken for
    /// [`UNSEEN_AFTER`]: nothing shows the stream.
    pub fn unseen(&self) -> bool {
        self.mapping.slots().waiting()
            && self
                .written
                .is_some_and(|written| written.elapsed() >= UNSEEN_AFTER)
    }

    /// Hands `frame`, decoded on `device`, to the window. False where the
    /// window holds every texture, and the picture is dropped.
    pub fn send(&mut self, device: &Device, frame: &D3d11Frame) -> Result<bool> {
        if self
            .copier
            .as_ref()
            .is_none_or(|copier| copier.device != device.number)
        {
            self.copier = Some(Copier::new(device)?);
        }
        let copier = self.copier.as_mut().context("no copier")?;
        let slots = self.mapping.slots();
        let waiting = slots.waiting();
        let Some(slot) = slots.claim() else {
            return Ok(false);
        };
        let size = (frame.width, frame.height, frame.ten_bit);
        let copied = (|| {
            if copier.textures[slot]
                .as_ref()
                .is_none_or(|shared| shared.size != size)
            {
                let number = slots.new_texture();
                let name = texture_name(self.mapping.name(), number);
                copier.textures[slot] = None;
                copier.textures[slot] = Some(Shared::new(device, &name, number, size)?);
            }
            let shared = copier.textures[slot].as_ref().context("no texture")?;
            let number = shared.number;
            copier.copy(slot, frame)?;
            Ok::<_, anyhow::Error>(number)
        })();
        let texture = match copied {
            Ok(texture) => texture,
            Err(error) => {
                slots.abandon(slot);
                // Nothing of this device is trusted after a failure.
                self.copier = None;
                return Err(error);
            }
        };
        slots.publish(
            slot,
            &Described {
                texture,
                width: frame.width,
                height: frame.height,
                ten_bit: frame.ten_bit,
                color: frame.color,
                orientation: frame.orientation,
            },
        );
        if !waiting {
            self.written = Some(Instant::now());
        }
        Ok(true)
    }
}

impl Copier {
    fn new(device: &Device) -> Result<Self> {
        let device5: ID3D11Device5 = device
            .device
            .cast()
            .context("Direct3D 11 fences need Windows 10 1703 or newer")?;
        let mut fence: Option<ID3D11Fence> = None;
        // SAFETY: a live device; the fence is stored on success.
        unsafe { device5.CreateFence(0, D3D11_FENCE_FLAG_NONE, &mut fence) }
            .context("could not make a fence")?;
        // SAFETY: an unnamed event that resets as a wait takes it.
        let done = unsafe { CreateEventW(None, false, false, None) }?;
        Ok(Self {
            device: device.number,
            context: device.context.cast()?,
            fence: fence.context("no fence")?,
            done: Handle(done),
            copies: 0,
            textures: std::array::from_fn(|_| None),
        })
    }

    /// Copies `frame` into the texture of `slot`, and waits for the GPU to
    /// have done it.
    fn copy(&mut self, slot: usize, frame: &D3d11Frame) -> Result<()> {
        let shared = self.textures[slot].as_ref().context("no texture")?;
        let picture = D3D11_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: frame.width,
            bottom: frame.height,
            back: 1,
        };
        self.copies += 1;
        // SAFETY: both textures are of the same format, the box is within
        // both, and the decoder's slice is its subresource.
        unsafe {
            self.context.CopySubresourceRegion(
                &shared.texture,
                0,
                0,
                0,
                0,
                &frame.texture,
                frame.slice,
                Some(&picture),
            );
            self.context.Signal(&self.fence, self.copies)?;
            self.context.Flush();
            self.fence.SetEventOnCompletion(self.copies, self.done.0)?;
            ensure!(
                WaitForSingleObject(self.done.0, COPY_WAIT_MS) == WAIT_OBJECT_0,
                "the GPU didn't finish a copy"
            );
        }
        Ok(())
    }
}

impl Shared {
    fn new(
        device: &Device,
        name: &str,
        number: u32,
        size @ (width, height, ten_bit): (u32, u32, bool),
    ) -> Result<Self> {
        let description = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: if ten_bit {
                DXGI_FORMAT_P010
            } else {
                DXGI_FORMAT_NV12
            },
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0)
                as u32,
        };
        let mut texture = None;
        // SAFETY: a whole description, and no first contents.
        unsafe {
            device
                .device
                .CreateTexture2D(&description, None, Some(&mut texture))
        }
        .context("could not make a shared texture")?;
        let texture: ID3D11Texture2D = texture.context("no texture")?;
        let resource: IDXGIResource1 = texture.cast()?;
        // SAFETY: a texture made for NT handles, shared under a new name.
        let shared =
            unsafe { resource.CreateSharedHandle(None, GENERIC_ALL.0, &HSTRING::from(name)) }
                .context("could not share a texture")?;
        Ok(Self {
            texture,
            _name: Handle(shared),
            number,
            size,
        })
    }
}
