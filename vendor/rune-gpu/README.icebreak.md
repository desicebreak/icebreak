# Icebreak NV12 and P010 video in Rune's Vulkan and DirectX 12 backends

This is `crates/rune-gpu` of [Rune](https://github.com/anomalyco/rune) at rev
158edb00bcd15de5f28a074ae723ea326960504d, the one the window is pinned to, under
Rune's MIT licence (LICENSE). Icebreak's `Cargo.toml` patches it in over the git
dependency, `[patch."https://github.com/anomalyco/rune"]`, so every other Rune
crate still builds from the git source.

The stream worker decodes watched streams on the GPU into NV12 DMA-BUFs, and the
window imports them through `rune::native_surface::linux`
([video on the GPU](../../docs/client/video.md)). Rune's own Vulkan backend
never offered `Features::TEXTURE_FORMAT_NV12`, which Rune's device asks for and
its DMA-BUF importer needs, so `import_formats` listed no NV12 on any GPU and
the worker decoded on the CPU. Past that, its copy validation refused the
importer's copy of one NV12 plane into an R8 or RG8 texture.

Changes, marked `Icebreak:` in the source:

- `src/vulkan/instance.rs`: an adapter offers `TEXTURE_FORMAT_NV12` and
  `TEXTURE_FORMAT_P010` when it has sampler YCbCr conversion (Vulkan 1.1) and
  samples and copies the biplanar format with optimal tiling
  (`biplanar_video_features`).
- `src/vulkan/instance.rs`: it offers `TEXTURE_FORMAT_16BIT_NORM` when it
  samples, filters and copies the 16-bit normalised formats (`norm16_features`).
  Rune's device already asks for it, and its importer copies P010's planes into
  `R16Unorm` and `Rg16Unorm` textures, so without it no 10-bit video imports.
- `src/dx12/device/mod.rs`: an adapter offers `TEXTURE_FORMAT_16BIT_NORM`,
  for the same importer on Windows: every Direct3D 12 device samples and filters
  R16 and R16G16 UNORM.
- `src/vulkan/query.rs`: `copy_texture_to_texture` compares the format of the
  plane an aspect names (`aspect_specific_format`: NV12's `Plane0` is R8,
  `Plane1` RG8), as `vkCmdCopyImage` does, and takes the block size from it.
- `src/vulkan/command.rs`: `reset_after_completion_with` resets and reuses the
  `VkCommandPool` instead of destroying and recreating it whenever `free` is
  non-empty; it only reclaims when unused buffers exceed 32 (or cooldown trim
  fires).
- `src/vulkan/descriptors.rs`: `DescriptorArena::allocate` checks existing
  chunks with free capacity (newest first) before allocating a new 256-set pool.
- `src/vulkan/upload_ring.rs`: `seal_pending_pins` deduplicates slab pointers
  with a `HashSet<usize>` when more than 4 slabs are passed, avoiding an O(N²)
  scan.
- `Cargo.toml`: `workspace = true` keys written out from Rune's workspace as
  of that rev (the Rune crates as git dependencies on the same rev, the lints,
  the edition, the licence), because the crate is no longer in Rune's
  workspace; and `unused_imports` allowed, for imports only its own tests use,
  which Cargo shows for a path dependency.
- `tests/`, Rune's integration tests of the crate, are left out. Cargo doesn't
  test a crate outside the workspace that has dev-dependencies, so its unit
  tests don't run here either; one of them reads a shader from
  `rune-render-fx`, which isn't here.

The change as a patch for Rune, to offer upstream: `upstream.patch`.

To move to a newer Rune rev: copy `crates/rune-gpu` from it again without
`tests/`, write out its `workspace = true` keys, apply `upstream.patch` (or drop
the copy, if Rune has merged it), and change `rev` in `Cargo.toml` to match the
rev the workspace uses.
