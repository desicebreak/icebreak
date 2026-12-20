# Icebreak libva 2.24 fix

This is cros-libva 0.0.12 from crates.io, the version cros-codecs 0.0.6
asks for, under its original BSD-3-Clause license (as the crate's manifest
declares; the published crate ships no licence file). It binds libva for
icebreak-media-hw's VA-API decoders.

libva 2.24 added `seg_id_block_size` and `va_reserved8` to
`VAEncPictureParameterBufferVP9`, and the crate builds that struct field by
field, so it doesn't compile against the headers the Nix shell has.

Changes, marked `Icebreak:` in the source:

- `src/buffer/vp9.rs`: the VP9 encoder's picture parameters fill the
  fields they don't name with zeros (`..Default::default()`), which is what
  libva's own headers ask of reserved fields. Icebreak doesn't encode VP9.
- `Cargo.toml`: lints for the version checks its build script sets and the
  buffers' fields it keeps for libva, which Cargo would warn of in a path
  dependency.
- `Android.bp` and `.cargo_vcs_info.json`, which nothing here reads, are
  left out.

Drop this copy once cros-codecs depends on a cros-libva that builds against
libva 2.24.
