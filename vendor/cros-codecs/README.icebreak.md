# Icebreak decoding and encoding fixes

This is cros-codecs 0.0.6 from crates.io, under its BSD-3-Clause licence.
icebreak-media-hw decodes AV1, H265, H264 and VP9 with its stateless
VA-API decoders. These changes make them decode on NVIDIA's VA-API driver,
show each live picture as soon as it's decoded, and fail on a bad packet
instead of panicking. It also encodes H264 from a screen capture with the
stateless VA-API encoder.

Changes, marked `Icebreak:` in the source:

- `src/backend/vaapi/decoder.rs`: the context made before the stream's
  size is known is 256×256 instead of 16×16, which NVDEC refuses, so no
  decoder opened on nvidia-vaapi-driver.
- `src/decoder/stateless/h264.rs` and `src/decoder/stateless/h265.rs`: an
  access unit delimiter finishes the current picture (it starts the next
  access unit). Before, a picture finished only when the next one's first
  slice came, a frame late.
- `src/codec/h264/dpb.rs` and `src/decoder/stateless/h264.rs`: pictures
  leave the DPB once more of them wait for output than the stream reorders
  (C.4.5.3), not only once it is full. A stream that counts pictures the
  third way (`pic_order_cnt_type` 2) reorders none. Before, H264 came out
  up to a full DPB late.
- `src/codec/av1/parser.rs`: an OBU without its size in a low-overhead
  stream is an error, not a failed `assert!`.
- `src/encoder/stateless/predictor.rs`: a keyframe asked for starts a new
  sequence, an IDR picture with its SPS and PPS. Before, it was an I
  picture inside the sequence, which a viewer who joins midway can't start
  from.
- `src/encoder/stateless/h264.rs`: `StatelessEncoder::new_h264` is public,
  for a backend whose pictures are pooled NV12 surfaces the encoder's
  caller converts a capture into; `new_vaapi` makes only backends that
  import a `VideoFrame`.
- `Cargo.toml`: the examples, which aren't shipped, are left out, and the
  lints for the `fuzzing` cfg and elided lifetimes, which Cargo would warn
  of in a path dependency, are allowed.
- The test data under `src/` (bitstreams and their checksums), which only
  cros-codecs' own tests read, is left out.

Drop this copy once a cros-codecs release decodes on NVIDIA, outputs
pictures without waiting for the next one, and makes an IDR picture when
asked for a keyframe.
