# Icebreak changes

This is cros-libva 0.0.13 from crates.io, under its original BSD-3-Clause license (as the crate's manifest
declares; the published crate ships no licence file). It binds libva for
icebreak-media-hw's VA-API capture and presentation surfaces.

libva 2.24 added `seg_id_block_size` and `va_reserved8` to
`VAEncPictureParameterBufferVP9`, and the crate builds that struct field by
field, so it doesn't compile against the headers the Nix shell has.

Changes, marked `Icebreak:` in the source:

- `src/display.rs` exposes the display handle borrowed by FFmpeg.
- `src/buffer/vp9.rs`: the VP9 encoder's picture parameters fill the
  fields they don't name with zeros (`..Default::default()`), which is what
  libva's own headers ask of reserved fields. Icebreak doesn't encode VP9.
- `src/surface.rs`: `Surface::borrowed` makes a second handle on a surface
  another `Surface` owns, which doesn't destroy it when dropped, so
  icebreak-media-hw keeps its decoders' surfaces and exports each once.
  `Surface::export_prime_separate` exports each plane as a layer of its
  own, the only way nvidia-vaapi-driver exports.
- `src/buffer/vpp.rs`, `src/buffer.rs`, `libva-wrapper.h`,
  `bindgen_gen.rs`: video processing (`va_vpp.h`). `BufferType::
  ProcPipelineParameter` wraps `VAProcPipelineParameterBuffer`, with the
  source and output rectangles and colours, so icebreak-media-hw turns a
  screen capture's RGB into the NV12 an encoder takes, scaled, on the GPU.
  The `Buffer` made of it keeps the rectangles, which libva reads when the
  picture ends.
- `Cargo.toml`: lints for the version checks its build script sets and the
  buffers' fields it keeps for libva, which Cargo would warn of in a path
  dependency.
- `Android.bp` and `.cargo_vcs_info.json`, which nothing here reads, are
  left out.

Drop this copy once cros-codecs depends on a cros-libva that builds against
libva 2.24 and has all three.
