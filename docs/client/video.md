# Video on the GPU

Video is meant to stay on the GPU from decoder to screen, and from capture
to encoder. AV1, H265 and H264 are
decoded and encoded only in hardware; a GPU without the codec doesn't offer
it. VP9 is decoded in hardware where the GPU has it. VP8 has no hardware
path.

[`crates/icebreak-media-hw`](../../crates/icebreak-media-hw) holds what isn't
tied to a service:

- `Capabilities`: what one GPU decodes and encodes, per codec, and the
  codecs to offer in each direction.
- `GpuFrame`: a decoded picture as GPU memory. On Linux it is a DMA-BUF
  (`DmabufFrame`): the buffer's planes as file descriptors, its DRM format
  and modifier, and a hold that gives the buffer back to the decoder when
  the window has drawn it.
- `HwDecoder` and `HwEncoder`, one per codec and GPU.
- `display`: whether the window draws with the GPU, and on which render
  node. Video needs the GPU renderer: under Rune's CPU renderer a frame
  can't be imported.
  `display::unavailable` gives the reason a stream can't be shown or sent.

## Linux

`linux::nodes` lists the render nodes (`/dev/dri/renderD*`) and the libva
driver for each kernel driver (`i915`/`xe` → `iHD`, `amdgpu` → `radeonsi`,
`nvidia` → `nvidia`). With the `vaapi` feature, which only the stream worker
turns on, `probe` asks a node's driver for its profiles and entrypoints
(VLD decodes, EncSlice encodes) and then exports a test surface as a
DMA-BUF; a driver that can't export decodes nothing.

`linux::vaapi::VaapiDecoder` decodes with cros-codecs' stateless VA-API
decoders into surfaces VA-API allocated, exported once each as NV12 with an
explicit modifier, which the window imports. A pool keeps the decoder's
reference pictures plus three for the window; a picture the window still
holds stays out of the pool. AV1 frames come from the RTP receiver with
their last OBU unsized, as DAVE leaves them, and get their sizes back
before cros-codecs' parser takes them. A frame that panics the parser is an
error, after which the caller starts a new decoder.

`linux::channel` carries frames from the stream worker to the window: a
`SOCK_SEQPACKET` socket pair the worker inherits (`ICEBREAK_GPU_FRAMES`
names its descriptor), with each buffer's descriptors sent once over
`SCM_RIGHTS` and then only its id per frame. The window answers when it has
let a frame go. The worker holds back once three frames are out, and counts
the window as not looking when they've all been out for 250 ms.

What's left on the CPU: VP8, VP9 where the GPU lacks it, video files, and
the encoders until their hardware path lands. libva's driver is chosen per
node with `LIBVA_DRIVER_NAME`, so a host default such as `nvidia` doesn't
reach Intel's or AMD's GPU.

## Known gaps

- cros-codecs' H264 decoder holds pictures back until its picture buffer is
  full, ignoring a stream's `max_num_reorder_frames`, so a stream whose
  pictures come in bursts shows the newest of each burst. Discord's clients
  send a picture buffer of one, which this doesn't touch.
- nvidia-vaapi-driver allocates a surface's memory only when it's decoded
  into, so the probe's test export fails and NVIDIA GPUs decode nothing
  through VA-API.
