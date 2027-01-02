# Icebreak's NV12 and P010 copies in Rune's Vulkan and DirectX 12 backends

This is `crates/rune-gpu` of [Rune](https://github.com/anomalyco/rune) at rev
0d37cf922cfcb891d4fad74a70f79cd95b99cd72, the one the window is pinned to, under
Rune's MIT licence (LICENSE). Icebreak's `Cargo.toml` patches it in over the git
dependency, `[patch."https://github.com/anomalyco/rune"]`, so every other Rune
crate still builds from the git source.

The stream worker decodes watched streams on the GPU into NV12 DMA-BUFs, and the
window imports them through `rune::native_surface::linux`
([video on the GPU](../../docs/client/video.md)). Where a device can't sample
such a buffer directly, the importer copies each plane into an R8 or RG8
texture, which Rune's Vulkan backend refuses: it compares the whole format, and
asks both sides for the same aspect.

Changes, marked `Icebreak:` in the source:

- `src/vulkan/copy_check.rs`: a texture copy compares the format of the plane an
  aspect names (`copied_format`: NV12's `Plane0` is R8, `Plane1` RG8), as
  `vkCmdCopyImage` does, takes the block size from it, and pairs a plane with a
  single-plane format's colour aspect. `a_plane_copies_into_its_own_format`
  tests it.
- `src/dx12/device/adapter.rs`: an adapter offers `TEXTURE_FORMAT_16BIT_NORM`,
  which the importer needs for P010 on Windows: every Direct3D 12 device samples
  and filters R16 and R16G16 UNORM.
- `src/vulkan/command.rs`: `reset_after_completion_with` resets and reuses the
  `VkCommandPool` instead of destroying and recreating it whenever `free` is
  non-empty; it only reclaims when unused buffers exceed 32 (or cooldown trim
  fires).
- `src/vulkan/spare_images.rs`: an image the GPU is done with is kept two
  seconds, with its memory, for the next texture of the same shape; 64 MiB at
  most, and none once the window rests. A scrolling window lets its full-size
  targets go and makes them again, and a phone's driver takes milliseconds to
  allocate one. Its tests need only the store, `Spares`.
- `Cargo.toml`: `workspace = true` keys written out from Rune's workspace as
  of that rev (the Rune crates as git dependencies on the same rev, the lints,
  the edition, the licence), because the crate is no longer in Rune's
  workspace; and `unused_imports` allowed, for imports only its own tests use,
  which Cargo shows for a path dependency.
- `tests/`, Rune's integration tests of the crate, are left out. Cargo doesn't
  test a crate outside the workspace that has dev-dependencies, so its unit
  tests don't run here either: run them in a Rune checkout.

The change as a patch for Rune, to offer upstream: `upstream.patch`.

To move to a newer Rune rev, see
[Rune's crates](../../CONTRIBUTING.md#moving-rune): `scripts/vendor-rune` copies
the crate again and applies `upstream.patch`.
