//! The GPU's work on a captured picture: scaling and, from an HDR screen,
//! tone mapping into RGBA, then into the NV12 texture NVENC reads, with the
//! shaders in `shaders.hlsl`. Nothing here brings a picture to the processor
//! but [`Converter::read`], the small one for the window's preview and
//! Discord's.

use anyhow::{Context, Result, bail};
use windows::{
    Win32::Graphics::{
        Direct3D::{
            D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
            Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile},
            ID3DBlob,
        },
        Direct3D11::{
            D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
            D3D11_BUFFER_DESC, D3D11_COMPARISON_NEVER, D3D11_CPU_ACCESS_READ,
            D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
            D3D11_RENDER_TARGET_VIEW_DESC, D3D11_RTV_DIMENSION_TEXTURE2D, D3D11_SAMPLER_DESC,
            D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
            D3D11_USAGE_STAGING, D3D11_VIEWPORT, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
            ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState,
            ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
        },
        Dxgi::Common::{
            DXGI_FORMAT, DXGI_FORMAT_NV12, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM,
            DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
        },
    },
    core::{PCSTR, s},
};

use super::curve;

const SHADERS: &str = include_str!("shaders.hlsl");

/// `shaders.hlsl`'s constant buffer.
#[repr(C)]
struct Params {
    scale: [f32; 2],
    source: [f32; 2],
    taps: [i32; 2],
    white: f32,
    knee: f32,
    peak: f32,
    unused: [f32; 3],
    y_row: curve::Row,
    u_row: curve::Row,
    v_row: curve::Row,
}

impl Params {
    fn new(source: (u32, u32), output: (u32, u32), hdr: Option<curve::Hdr>) -> Self {
        let [y_row, u_row, v_row] = curve::BT601;
        Self {
            scale: [
                source.0 as f32 / output.0 as f32,
                source.1 as f32 / output.1 as f32,
            ],
            source: [source.0 as f32, source.1 as f32],
            taps: [
                curve::taps(source.0, output.0) as i32,
                curve::taps(source.1, output.1) as i32,
            ],
            white: hdr.map_or(0.0, |screen| screen.white),
            knee: curve::KNEE,
            peak: hdr.map_or(0.0, |screen| screen.peak),
            unused: [0.0; 3],
            y_row,
            u_row,
            v_row,
        }
    }
}

/// A texture the GPU draws into and reads.
struct Target {
    texture: ID3D11Texture2D,
    render: ID3D11RenderTargetView,
    view: ID3D11ShaderResourceView,
    size: (u32, u32),
}

/// An NV12 texture NVENC reads, with a view of each of its planes.
struct Nv12 {
    texture: ID3D11Texture2D,
    luma: ID3D11RenderTargetView,
    chroma: ID3D11RenderTargetView,
}

/// A small RGBA copy the processor reads.
struct Readback {
    target: Target,
    staging: ID3D11Texture2D,
}

pub(super) struct Converter {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vertex: ID3D11VertexShader,
    scale: ID3D11PixelShader,
    luma: ID3D11PixelShader,
    chroma: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    constants: ID3D11Buffer,
    /// The stream's picture in RGBA, at its size.
    scaled: Target,
    /// The encoder's input, two so that it never draws into the one being
    /// read.
    planes: [Nv12; 2],
    next: usize,
    /// The captured picture last drawn, by its count and the white it was
    /// mapped with: a still screen is drawn once.
    drawn: Option<(u64, Option<curve::Hdr>)>,
    /// The copies read back, kept by size: the preview's and the thumbnail's.
    readbacks: Vec<Readback>,
}

impl Converter {
    pub(super) fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        size: (u32, u32),
    ) -> Result<Self> {
        let code = compile(s!("vs_main"), s!("vs_5_0"))?;
        let mut vertex = None;
        // SAFETY: the bytes are a compiled vertex shader.
        unsafe { device.CreateVertexShader(bytes(&code), None, Some(&mut vertex)) }
            .context("the vertex shader")?;
        let pixel = |entry| -> Result<ID3D11PixelShader> {
            let code = compile(entry, s!("ps_5_0"))?;
            let mut shader = None;
            // SAFETY: the bytes are a compiled pixel shader.
            unsafe { device.CreatePixelShader(bytes(&code), None, Some(&mut shader)) }
                .context("a pixel shader")?;
            shader.context("a pixel shader")
        };
        let sampler_desc = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let mut sampler = None;
        // SAFETY: the description is whole.
        unsafe { device.CreateSamplerState(&sampler_desc, Some(&mut sampler)) }
            .context("the sampler")?;
        let constant_desc = D3D11_BUFFER_DESC {
            ByteWidth: size_of::<Params>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        let mut constants = None;
        // SAFETY: a buffer with no first contents.
        unsafe { device.CreateBuffer(&constant_desc, None, Some(&mut constants)) }
            .context("the shaders' constants")?;
        Ok(Self {
            device: device.clone(),
            context: context.clone(),
            vertex: vertex.context("the vertex shader")?,
            scale: pixel(s!("ps_scale"))?,
            luma: pixel(s!("ps_luma"))?,
            chroma: pixel(s!("ps_chroma"))?,
            sampler: sampler.context("the sampler")?,
            constants: constants.context("the shaders' constants")?,
            scaled: target(device, size)?,
            planes: [nv12(device, size)?, nv12(device, size)?],
            next: 0,
            drawn: None,
            readbacks: Vec::new(),
        })
    }

    pub(super) fn size(&self) -> (u32, u32) {
        self.scaled.size
    }

    /// Draws `source`, of `source_size`, into the next NV12 texture: tone
    /// mapped from scRGB when `hdr` says the screen is HDR. The same
    /// picture again, as `count` says, gives the texture drawn before.
    pub(super) fn convert(
        &mut self,
        source: &ID3D11Texture2D,
        source_size: (u32, u32),
        hdr: Option<curve::Hdr>,
        count: u64,
    ) -> Result<&ID3D11Texture2D> {
        if self.drawn == Some((count, hdr)) {
            return Ok(&self.planes[self.next].texture);
        }
        let mut view = None;
        // SAFETY: the texture was made with BIND_SHADER_RESOURCE.
        unsafe {
            self.device
                .CreateShaderResourceView(source, None, Some(&mut view))
        }
        .context("reading the captured picture")?;
        let view = view.context("reading the captured picture")?;
        let size = self.size();
        self.bind();
        self.constants(&Params::new(source_size, size, hdr));
        self.pass(&self.scale, &view, &self.scaled.render, size);
        self.next = (self.next + 1) % self.planes.len();
        let planes = &self.planes[self.next];
        self.pass(&self.luma, &self.scaled.view, &planes.luma, size);
        let half = (size.0 / 2, size.1 / 2);
        self.pass(&self.chroma, &self.scaled.view, &planes.chroma, half);
        self.unbind();
        // SAFETY: a call on this thread's device context.
        unsafe { self.context.Flush() };
        // SAFETY: the device is there, or the calls before would have failed
        // too late to say: ask.
        unsafe { self.device.GetDeviceRemovedReason() }.context("the graphics card went away")?;
        self.drawn = Some((count, hdr));
        Ok(&self.planes[self.next].texture)
    }

    /// The last picture converted, scaled to `size` in RGBA, copied into
    /// `pixels` (`width * height * 4` bytes).
    pub(super) fn read(&mut self, size: (u32, u32), pixels: &mut [u8]) -> Result<()> {
        let at = match self
            .readbacks
            .iter()
            .position(|readback| readback.target.size == size)
        {
            Some(at) => at,
            None => {
                // The preview and the thumbnail take one each.
                if self.readbacks.len() > 1 {
                    self.readbacks.remove(0);
                }
                self.readbacks.push(Readback {
                    target: target(&self.device, size)?,
                    staging: staging(&self.device, size)?,
                });
                self.readbacks.len() - 1
            }
        };
        self.bind();
        self.constants(&Params::new(self.size(), size, None));
        let readback = &self.readbacks[at];
        self.pass(
            &self.scale,
            &self.scaled.view,
            &readback.target.render,
            size,
        );
        self.unbind();
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        let (width, height) = (size.0 as usize, size.1 as usize);
        if pixels.len() < width * height * 4 {
            bail!("too small a buffer for the preview");
        }
        // SAFETY: the staging texture is the target's size and format; its
        // mapped rows are RowPitch apart, each at least `width * 4` long.
        unsafe {
            self.context
                .CopyResource(&readback.staging, &readback.target.texture);
            self.context
                .Map(&readback.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .context("reading the preview back")?;
            for (row, into) in pixels.chunks_exact_mut(width * 4).take(height).enumerate() {
                let from = std::slice::from_raw_parts(
                    mapped
                        .pData
                        .cast::<u8>()
                        .add(row * mapped.RowPitch as usize),
                    width * 4,
                );
                into.copy_from_slice(from);
            }
            self.context.Unmap(&readback.staging, 0);
        }
        Ok(())
    }

    fn bind(&self) {
        // SAFETY: the pipeline objects belong to this device.
        unsafe {
            self.context.IASetInputLayout(None);
            self.context
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.context.VSSetShader(&self.vertex, None);
            self.context
                .PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            self.context
                .PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
        }
    }

    fn constants(&self, params: &Params) {
        // SAFETY: the buffer is as long as the structure.
        unsafe {
            self.context.UpdateSubresource(
                &self.constants,
                0,
                None,
                (&raw const *params).cast(),
                0,
                0,
            );
        }
    }

    fn pass(
        &self,
        shader: &ID3D11PixelShader,
        input: &ID3D11ShaderResourceView,
        output: &ID3D11RenderTargetView,
        (width, height): (u32, u32),
    ) {
        let viewport = D3D11_VIEWPORT {
            Width: width as f32,
            Height: height as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        // SAFETY: views and shaders of this device; the input is unbound
        // before it's drawn into again.
        unsafe {
            self.context
                .OMSetRenderTargets(Some(&[Some(output.clone())]), None);
            self.context.RSSetViewports(Some(&[viewport]));
            self.context.PSSetShader(shader, None);
            self.context
                .PSSetShaderResources(0, Some(&[Some(input.clone())]));
            self.context.Draw(3, 0);
            self.context.PSSetShaderResources(0, Some(&[None]));
        }
    }

    /// Leaves no texture bound, so that NVENC may map what was drawn.
    fn unbind(&self) {
        // SAFETY: unbinding.
        unsafe { self.context.OMSetRenderTargets(None, None) };
    }
}

/// `entry` of the shaders, compiled for `profile`.
fn compile(entry: PCSTR, profile: PCSTR) -> Result<ID3DBlob> {
    let mut code = None;
    let mut errors = None;
    // SAFETY: the source is as long as it's said to be, and the names are
    // NUL-terminated literals.
    let compiled = unsafe {
        D3DCompile(
            SHADERS.as_ptr().cast(),
            SHADERS.len(),
            PCSTR::null(),
            None,
            None,
            entry,
            profile,
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(error) = compiled {
        let said = errors.map_or_else(String::new, |errors| {
            String::from_utf8_lossy(bytes(&errors)).into_owned()
        });
        bail!("compiling the shaders: {error} {said}");
    }
    code.context("compiling the shaders gave no code")
}

fn bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: a blob owns that many bytes while it lives.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

fn texture(
    device: &ID3D11Device,
    (width, height): (u32, u32),
    format: DXGI_FORMAT,
    bind: u32,
    staging: bool,
) -> Result<ID3D11Texture2D> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: if staging {
            D3D11_USAGE_STAGING
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: bind,
        CPUAccessFlags: if staging {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else {
            0
        },
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: the description is whole, and the texture starts empty.
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
        .with_context(|| format!("a {width}x{height} texture"))?;
    texture.context("a texture")
}

fn target(device: &ID3D11Device, size: (u32, u32)) -> Result<Target> {
    let texture = texture(
        device,
        size,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        false,
    )?;
    let mut view = None;
    // SAFETY: the texture binds as a shader resource.
    unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut view)) }
        .context("a view of a texture")?;
    Ok(Target {
        render: render(device, &texture, DXGI_FORMAT_R8G8B8A8_UNORM)?,
        view: view.context("a view of a texture")?,
        texture,
        size,
    })
}

fn staging(device: &ID3D11Device, size: (u32, u32)) -> Result<ID3D11Texture2D> {
    texture(device, size, DXGI_FORMAT_R8G8B8A8_UNORM, 0, true)
}

fn render(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
    format: DXGI_FORMAT,
) -> Result<ID3D11RenderTargetView> {
    let desc = D3D11_RENDER_TARGET_VIEW_DESC {
        Format: format,
        ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
        ..Default::default()
    };
    let mut view = None;
    // SAFETY: the texture binds as a render target, in this format or, for
    // NV12, in one that names a plane of it.
    unsafe { device.CreateRenderTargetView(texture, Some(&desc), Some(&mut view)) }
        .context("drawing into a texture")?;
    view.context("drawing into a texture")
}

fn nv12(device: &ID3D11Device, size: (u32, u32)) -> Result<Nv12> {
    let texture = texture(
        device,
        size,
        DXGI_FORMAT_NV12,
        D3D11_BIND_RENDER_TARGET.0 as u32,
        false,
    )?;
    Ok(Nv12 {
        luma: render(device, &texture, DXGI_FORMAT_R8_UNORM)?,
        chroma: render(device, &texture, DXGI_FORMAT_R8G8_UNORM)?,
        texture,
    })
}
