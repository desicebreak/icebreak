# Icebreak's changes to Rune's video surface

This is `crates/rune-media-surface` of [Rune](https://github.com/anomalyco/rune)
at rev 158edb00bcd15de5f28a074ae723ea326960504d, the one the window is pinned
to, under Rune's MIT licence (LICENSE). Icebreak's `Cargo.toml` patches it in
over the git dependency, `[patch."https://github.com/anomalyco/rune"]`, so every
other Rune crate still builds from the git source.

The stream worker decodes watched streams on the GPU into NV12 DMA-BUFs (P010
for 10-bit streams), and the
window imports them through `rune::native_surface::linux`
([video on the GPU](../../docs/client/video.md)). Rune imports NV12 as one
`G8_B8R8_2PLANE_420_UNORM` image and copies its two planes into R8 and RG8
textures, which works on Intel. On NVIDIA (driver 620.85, nvidia-vaapi-driver
0.0.18) the chroma of that image reads as zeros, so every picture is green, when
the planes come in two DMA-BUFs (the driver's default); with
`NVD_SINGLE_BUFFER=1`, one DMA-BUF, the chroma is mis-detiled. mpv and GStreamer
import these buffers one plane per image instead, and so does this. P010 reads
the same way (green pictures) and is imported the same way, as R16 and RG16.

Changes, marked `Icebreak:` in the source:

- `src/native_surface/linux/planes.rs` (new): NV12 or P010 with two planes and
  an NVIDIA modifier (vendor byte `0x03`) is imported as two images, R8 luma and
  RG8 chroma (R16 and RG16 for P010), each from its plane's file, offset, pitch
  and modifier, when the device samples both formats with that modifier as
  one-plane images (and, for P010, has `TEXTURE_FORMAT_16BIT_NORM`). Each
  image has its own dedicated memory, as NVIDIA requires. Each plane is
  checked at its own modifier: the driver tiles the chroma of a picture up to
  about 160 rows tall in shorter blocks than its luma.
- `src/native_surface/dmabuf_format/import.rs`: `validate_buffer_planes`
  takes such NV12's or P010's planes at differing NVIDIA modifiers
  (`DRM_FORMAT_MOD_VENDOR_NVIDIA` in `dmabuf_format.rs`), with a case in
  `dmabuf_format_tests.rs`.
- `src/native_surface/linux/importer.rs`: such buffers skip `plan_import` and
  are sampled directly, as the copy fallback's two textures are: no copy. The
  direct-sample cache entry holds two textures and two images.
- `src/native_surface/linux.rs`: `DirectSampleState` keeps both images, for the
  queue-family acquire and release barriers of each draw that samples them (one
  image twice for the formats sampled as one).
- `src/native_surface/linux/vulkan.rs`: `query_importable` and
  `allocate_dmabuf_memory` visible to `planes.rs`.
- `Cargo.toml`: `workspace = true` keys written out from Rune's workspace as of
  that rev (the Rune crates as git dependencies on the same rev, the lints, the
  edition, the licence), because the crate is no longer in Rune's workspace.
- `tests/`, Rune's integration tests of the crate, are left out; Cargo doesn't
  test a crate outside the workspace that has dev-dependencies. Icebreak's
  `crates/icebreak-rune-calls/src/gpu_pictures/colour_tests.rs` draws each
  codec's pictures from each GPU through this importer and checks their colours.
- `src/native_surface/android.rs`: `HardwareBuffer::with_crop`, so a picture
  that is a part of its buffer, as Android's decoders make, shows only that
  part.
- `src/native_surface/linux/importer.rs`: `opened` stores each entry's byte
  count and `Importer::opened_bytes` tracks the total incrementally so eviction
  avoids upgrading every `Weak<DmabufBuffer>`.
- `src/native_surface/fence/fd_wait.rs` (new) and
  `src/native_surface/fence/waiter.rs`: Linux/Android `sync_file` fences defer
  via `ImportStep::DeferredFd` and share a single multi-fd `poll(2)` with an
  `eventfd` wake handle, eliminating 125–500 Hz polling wakeups.

The change as a patch for Rune, to offer upstream: `upstream.patch`.

## Tone mapping as the share does

Icebreak tone maps an HDR screen on the sharer's side
(`crates/icebreak-media-hw/src/linux/vulkan/tonemap.wgsl`). A watched HDR
stream uses Rune's `ColorInfo` instead, and Rune's BT.2390 curve shows the SDR
white of a 1000 cd/m² picture on an SDR window much darker than the share does.
So Linux and Android draw `src/native_surface/video_vulkan.wgsl`, a copy of
`video.wgsl` that follows the share's curve on an SDR window: SDR white at
203 cd/m², BT.709 primaries first, then a shoulder from 0.9 that reaches white
at the content's peak. An HDR window keeps Rune's curve. `tonemap.patch` is the
difference between the two files; it is a choice for Icebreak, apart from the
NVIDIA fix. Windows, macOS and iOS keep `video.wgsl` and its precompiled
bytecode. `the_tone_map_keeps_sdr_content` and the pictures beside it in
`crates/icebreak-rune-calls/src/gpu_pictures/hdr_tests.rs` check the values.

`shaders/vulkan/surface_vulkan.spv` and `src/native_surface/spv_table.rs` are
built from `video_vulkan.wgsl`. Vulkan finds the pass in that archive by a hash
of its source, and draws nothing from a source it doesn't hold when no WGSL
compiler is registered, so rebuild both after any change to the file: in a
writable copy of Rune at the rev above, put `video_vulkan.wgsl` in place of
`crates/rune-media-surface/src/native_surface/video.wgsl`, run
`scripts/precompile-spv-shaders.sh` and copy the two files back.

To move to a newer Rune rev: copy `crates/rune-media-surface` from it again
without `tests/`, write out its `workspace = true` keys, apply `upstream.patch`
(unless Rune has merged it), make `video_vulkan.wgsl` again from the new
`video.wgsl` and `tonemap.patch`, point Linux and Android's `WGSL` in
`src/native_surface/pipeline.rs` (and `spv_tests.rs`) at it, rebuild the SPIR-V
archive as above, and change `rev` in `Cargo.toml` to match the rev the workspace uses.
