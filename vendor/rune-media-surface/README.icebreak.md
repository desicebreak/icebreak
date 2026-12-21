# Icebreak NV12 video from NVIDIA in Rune's DMA-BUF importer

This is `crates/rune-media-surface` of [Rune](https://github.com/anomalyco/rune)
at rev 158edb00bcd15de5f28a074ae723ea326960504d, the one the window is pinned
to, under Rune's MIT licence (LICENSE). Icebreak's `Cargo.toml` patches it in
over the git dependency, `[patch."https://github.com/anomalyco/rune"]`, so every
other Rune crate still builds from the git source.

The stream worker decodes watched streams on the GPU into NV12 DMA-BUFs, and the
window imports them through `rune::native_surface::linux`
([video on the GPU](../../docs/client/video.md)). Rune imports NV12 as one
`G8_B8R8_2PLANE_420_UNORM` image and copies its two planes into R8 and RG8
textures, which works on Intel. On NVIDIA (driver 620.85, nvidia-vaapi-driver
0.0.18) the chroma of that image reads as zeros, so every picture is green, when
the planes come in two DMA-BUFs (the driver's default); with
`NVD_SINGLE_BUFFER=1`, one DMA-BUF, the chroma is mis-detiled. mpv and GStreamer
import these buffers one plane per image instead, and so does this.

Changes, marked `Icebreak:` in the source:

- `src/native_surface/linux/planes.rs` (new): NV12 with two planes and an NVIDIA
  modifier (vendor byte `0x03`) is imported as two images, R8 luma and RG8
  chroma, each from its plane's file, offset, pitch and modifier, when the
  device samples both formats with that modifier as one-plane images. Each
  image has its own dedicated memory, as NVIDIA requires. Each plane is
  checked at its own modifier: the driver tiles the chroma of a picture up to
  about 160 rows tall in shorter blocks than its luma.
- `src/native_surface/dmabuf_format/import.rs`: `validate_buffer_planes`
  takes such NV12's planes at differing NVIDIA modifiers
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

The change as a patch for Rune, to offer upstream: `upstream.patch`.

To move to a newer Rune rev: copy `crates/rune-media-surface` from it again
without `tests/`, write out its `workspace = true` keys, apply `upstream.patch`
(or drop the copy, if Rune has merged it), and change `rev` in `Cargo.toml` to
match the rev the workspace uses.
