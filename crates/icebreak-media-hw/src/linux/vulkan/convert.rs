//! The compute pass that turns a captured picture into the stream's NV12,
//! scaled, in a buffer on the GPU, and copies it into the encoder's input
//! picture; or into RGBA, for Discord's preview. An HDR picture is tone
//! mapped to SDR as it's sampled, by the same pass built with
//! `tonemap.wgsl`.

use std::{cell::OnceCell, sync::Arc};

use anyhow::{Context as _, Result};
use vulkanalia::{bytecode::Bytecode, prelude::v1_3::*, vk};

use super::context::Context;
use crate::color::{Color, Gamut, Transfer};

/// The pass's SPIR-V, compiled from `convert.wgsl` by the build script:
/// for SDR pictures, and for HDR ones.
const SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vulkan_convert.spv"));
const TONE_SHADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vulkan_convert_hdr.spv"));

/// The peak an HDR picture is taken to reach, in cd/m², when nothing says.
const PEAK_NITS: u16 = 1000;
/// What SDR white is in an HDR picture, in cd/m²; the shader's too.
const SDR_WHITE: u16 = 203;

/// The shader's push constants: the stream's size, the coded size, what
/// it samples and how it tone maps, padded to the struct's alignment.
#[repr(C)]
#[derive(Clone, Copy)]
struct Sizes {
    visible: [u32; 2],
    coded: [u32; 2],
    kind: u32,
    /// The picture's peak, SDR white being 1.
    peak: f32,
    /// Whether its primaries are BT.2020's.
    wide: u32,
    _pad: u32,
}

/// How an HDR picture, in PQ, is brought to SDR.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Tone {
    peak: f32,
    wide: bool,
}

impl Tone {
    /// What a picture of `color` needs; nothing for an SDR one.
    pub fn of(color: &Color) -> Option<Self> {
        (color.transfer == Transfer::Pq).then(|| Self {
            peak: f32::from(color.peak_nits.unwrap_or(PEAK_NITS).max(SDR_WHITE))
                / f32::from(SDR_WHITE),
            wide: color.gamut == Gamut::Bt2020,
        })
    }
}

/// What a captured picture holds, as the shader reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Rgb = 0,
    /// Two bytes a pixel, viewed as red and green: luma, then U or V by
    /// column.
    Yuyv = 1,
    /// Luma, with a half-size view of U and V.
    Nv12 = 2,
    /// Luma, with half-size views of U and of V.
    I420 = 3,
}

/// What the pass samples: a picture's view and its chroma's, NV12's in
/// `halves` and I420's in `halves` and `thirds`; the others repeat the
/// picture's view there, which goes unread.
#[derive(Clone, Copy)]
pub(super) struct Sampled {
    pub view: vk::ImageView,
    pub halves: vk::ImageView,
    pub thirds: vk::ImageView,
    pub kind: Kind,
    /// For an HDR picture; only RGB is one.
    pub tone: Option<Tone>,
}

impl Sampled {
    pub fn rgb(view: vk::ImageView, tone: Option<Tone>) -> Self {
        Self {
            view,
            halves: view,
            thirds: view,
            kind: Kind::Rgb,
            tone,
        }
    }
}

/// What a pass writes: NV12 for the encoder, or RGBA for the preview.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Output {
    Nv12,
    Rgba,
}

/// The convert pass's pipelines and the buffer they write.
pub(super) struct Converter {
    context: Arc<Context>,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    sdr: Passes,
    /// Built for the first HDR picture: most shares have none.
    hdr: OnceCell<Passes>,
    pool: vk::DescriptorPool,
    set: vk::DescriptorSet,
    sampler: vk::Sampler,
}

impl Converter {
    pub fn new(context: Arc<Context>) -> Result<Self> {
        let device = &context.device;
        // SAFETY: each object is made as the spec gives it and destroyed in
        // `Drop`, after the context's device has finished with it.
        unsafe {
            let bindings = [
                binding(0, vk::DescriptorType::SAMPLED_IMAGE),
                binding(1, vk::DescriptorType::SAMPLER),
                binding(2, vk::DescriptorType::STORAGE_BUFFER),
                binding(3, vk::DescriptorType::SAMPLED_IMAGE),
                binding(4, vk::DescriptorType::SAMPLED_IMAGE),
            ];
            let set_layout = device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::builder().bindings(&bindings),
                None,
            )?;
            let ranges = [vk::PushConstantRange {
                stage_flags: vk::ShaderStageFlags::COMPUTE,
                offset: 0,
                size: size_of::<Sizes>() as u32,
            }];
            let set_layouts = [set_layout];
            let layout = device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::builder()
                    .set_layouts(&set_layouts)
                    .push_constant_ranges(&ranges),
                None,
            )?;
            let sdr = Passes::new(&context, layout, SHADER)?;
            let sizes = [
                vk::DescriptorPoolSize {
                    type_: vk::DescriptorType::SAMPLED_IMAGE,
                    descriptor_count: 3,
                },
                vk::DescriptorPoolSize {
                    type_: vk::DescriptorType::SAMPLER,
                    descriptor_count: 1,
                },
                vk::DescriptorPoolSize {
                    type_: vk::DescriptorType::STORAGE_BUFFER,
                    descriptor_count: 1,
                },
            ];
            let pool = device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::builder()
                    .max_sets(1)
                    .pool_sizes(&sizes),
                None,
            )?;
            let set = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::builder()
                    .descriptor_pool(pool)
                    .set_layouts(&set_layouts),
            )?[0];
            let sampler = device.create_sampler(
                &vk::SamplerCreateInfo::builder()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                None,
            )?;
            Ok(Self {
                context: context.clone(),
                set_layout,
                layout,
                sdr,
                hdr: OnceCell::new(),
                pool,
                set,
                sampler,
            })
        }
    }

    /// The pipelines that read a picture as `tone` says.
    fn passes(&self, tone: Option<Tone>) -> Result<&Passes> {
        if tone.is_none() {
            return Ok(&self.sdr);
        }
        if let Some(passes) = self.hdr.get() {
            return Ok(passes);
        }
        let made = Passes::new(&self.context, self.layout, TONE_SHADER)
            .context("Vulkan can't tone map the HDR screen")?;
        Ok(self.hdr.get_or_init(|| made))
    }

    /// Records the pass that samples `source` (in `GENERAL` layout) to
    /// `visible`, writing `output` into `out`, padded to `coded` for NV12.
    /// The caller has waited for the last pass's work.
    pub unsafe fn record(
        &self,
        command: vk::CommandBuffer,
        source: Sampled,
        out: vk::Buffer,
        output: Output,
        visible: (u32, u32),
        coded: (u32, u32),
    ) -> Result<()> {
        let passes = self.passes(source.tone)?;
        // SAFETY: the caller keeps this function's contract: the handles it
        // passes were made on this device and live; the commands are
        // called as the Vulkan spec gives them.
        unsafe {
            let device = &self.context.device;
            let image = [vk::DescriptorImageInfo {
                sampler: vk::Sampler::null(),
                image_view: source.view,
                image_layout: vk::ImageLayout::GENERAL,
            }];
            let halves = [vk::DescriptorImageInfo {
                sampler: vk::Sampler::null(),
                image_view: source.halves,
                image_layout: vk::ImageLayout::GENERAL,
            }];
            let thirds = [vk::DescriptorImageInfo {
                sampler: vk::Sampler::null(),
                image_view: source.thirds,
                image_layout: vk::ImageLayout::GENERAL,
            }];
            let sampler = [vk::DescriptorImageInfo {
                sampler: self.sampler,
                image_view: vk::ImageView::null(),
                image_layout: vk::ImageLayout::UNDEFINED,
            }];
            let buffer = [vk::DescriptorBufferInfo {
                buffer: out,
                offset: 0,
                range: vk::WHOLE_SIZE,
            }];
            let writes = [
                vk::WriteDescriptorSet::builder()
                    .dst_set(self.set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&image),
                vk::WriteDescriptorSet::builder()
                    .dst_set(self.set)
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&sampler),
                vk::WriteDescriptorSet::builder()
                    .dst_set(self.set)
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&buffer),
                vk::WriteDescriptorSet::builder()
                    .dst_set(self.set)
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&halves),
                vk::WriteDescriptorSet::builder()
                    .dst_set(self.set)
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&thirds),
            ];
            device.update_descriptor_sets(&writes, &[] as &[vk::CopyDescriptorSet]);
            let (pipeline, groups) = match output {
                // Four pixels across and two down an invocation, 8x8 to a group.
                Output::Nv12 => (passes.nv12, (coded.0.div_ceil(32), coded.1.div_ceil(16))),
                Output::Rgba => (passes.rgba, (visible.0.div_ceil(8), visible.1.div_ceil(8))),
            };
            device.cmd_bind_pipeline(command, vk::PipelineBindPoint::COMPUTE, pipeline);
            device.cmd_bind_descriptor_sets(
                command,
                vk::PipelineBindPoint::COMPUTE,
                self.layout,
                0,
                &[self.set],
                &[],
            );
            let sizes = Sizes {
                visible: [visible.0, visible.1],
                coded: [coded.0, coded.1],
                kind: source.kind as u32,
                peak: source.tone.map_or(0.0, |tone| tone.peak),
                wide: source.tone.is_some_and(|tone| tone.wide).into(),
                _pad: 0,
            };
            // SAFETY: `Sizes` is plain numbers with no padding.
            let bytes =
                std::slice::from_raw_parts((&raw const sizes).cast::<u8>(), size_of::<Sizes>());
            device.cmd_push_constants(
                command,
                self.layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytes,
            );
            device.cmd_dispatch(command, groups.0, groups.1, 1);
        }
        Ok(())
    }
}

impl Drop for Converter {
    fn drop(&mut self) {
        // SAFETY: the encoder waits for each frame's work, so nothing uses
        // these any more.
        unsafe {
            let device = &self.context.device;
            device.destroy_sampler(self.sampler, None);
            device.destroy_descriptor_pool(self.pool, None);
            for passes in std::iter::once(&self.sdr).chain(self.hdr.get()) {
                device.destroy_pipeline(passes.nv12, None);
                device.destroy_pipeline(passes.rgba, None);
            }
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}

/// The pass's two pipelines from one of its builds.
struct Passes {
    nv12: vk::Pipeline,
    rgba: vk::Pipeline,
}

impl Passes {
    fn new(context: &Context, layout: vk::PipelineLayout, code: &[u8]) -> Result<Self> {
        let device = &context.device;
        let code = Bytecode::new(code).context("the convert shader isn't SPIR-V")?;
        // SAFETY: made as the spec gives it; the module is destroyed here,
        // and the pipelines by the converter.
        unsafe {
            let module = device.create_shader_module(
                &vk::ShaderModuleCreateInfo::builder()
                    .code_size(code.code_size())
                    .code(code.code()),
                None,
            )?;
            let pipeline = |entry: &[u8]| {
                let stage = vk::PipelineShaderStageCreateInfo::builder()
                    .stage(vk::ShaderStageFlags::COMPUTE)
                    .module(module)
                    .name(entry);
                let info = vk::ComputePipelineCreateInfo::builder()
                    .stage(stage)
                    .layout(layout);
                device
                    .create_compute_pipelines(vk::PipelineCache::null(), &[info], None)
                    .map(|(pipelines, _)| pipelines[0])
            };
            let made = pipeline(b"nv12\0").and_then(|nv12| Ok((nv12, pipeline(b"rgba\0")?)));
            device.destroy_shader_module(module, None);
            let (nv12, rgba) = made.context("Vulkan didn't build the convert pass")?;
            Ok(Self { nv12, rgba })
        }
    }
}

fn binding(index: u32, type_: vk::DescriptorType) -> vk::DescriptorSetLayoutBinding {
    vk::DescriptorSetLayoutBinding {
        binding: index,
        descriptor_type: type_,
        descriptor_count: 1,
        stage_flags: vk::ShaderStageFlags::COMPUTE,
        immutable_samplers: std::ptr::null(),
    }
}
