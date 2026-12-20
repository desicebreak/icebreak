# Video on the GPU

Video is meant to stay on the GPU from decoder to screen, and from capture
to encoder: AV1, H265 and H264 decoded and encoded only in hardware, a GPU
without a codec not offering it, VP9 decoded in hardware where the GPU has
it, and VP8, which has no hardware path, on the CPU. On Linux, watched Go
Live streams decode that way today; what still runs on the CPU is listed
under [Still on the CPU](#still-on-the-cpu).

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
  node. `display::unavailable` gives the reason video can't run one way,
  which `tile_view::unavailable_words` in `icebreak-rune-calls` puts into
  words.

## Watching a stream on Linux

1. The window says what it draws with. `run` records the CPU renderer
   (`call_video::note_renderer`); with the GPU, `gpu_pictures::note_display`
   records the render node Rune's Vulkan device imports DMA-BUFs on
   (`rune::native_surface::linux::import_target`), and the formats and
   modifiers it imports, once Rune has made it.
2. `Worker::watch` starts the stream worker. Under the CPU renderer the
   worker plays only the stream's sound and declares no video codec, and
   the stream's tile says "Video needs the GPU renderer" with where to turn
   it on. With a render node, the window makes a `SOCK_SEQPACKET` socket
   pair (`linux::channel`), keeps its end in the stream's `Frames`, and
   hands the other to the worker, which finds it by `ICEBREAK_GPU_FRAMES`.
   It sets `LIBVA_DRIVER_NAME` for that node's kernel driver (`i915`/`xe`
   → `iHD`, `amdgpu` → `radeonsi`, `nvidia` → `nvidia`), so a host default
   for another GPU doesn't apply. A window that never said, as in tests,
   gets pictures the CPU decodes.
3. The worker probes the node (`probe`: the driver's profiles and
   entrypoints, VLD to decode and EncSlice to encode, then a test surface
   exported as a DMA-BUF; a driver that can't export decodes nothing, and
   one whose NV12 modifier the window doesn't import decodes nothing for
   it). If
   it decodes AV1, H265 or H264, the worker tells Discord it decodes those
   it has, most wanted first, then VP8; otherwise it declares the CPU's
   list as before.
4. `VaapiDecoder` decodes with cros-codecs' stateless VA-API decoders into
   surfaces VA-API allocated, each exported once as NV12 with an explicit
   modifier. A pool keeps the decoder's reference pictures plus four for
   the window; a picture the window holds stays out of the pool. AV1 frames
   come from the RTP receiver with their last OBU unsized, as DAVE leaves
   them, and get their sizes back before cros-codecs' parser takes them. A
   frame that panics the parser is an error: the worker starts a new
   decoder and asks for a keyframe.
5. The worker sends each buffer's descriptors once over `SCM_RIGHTS`, then
   only its id per picture, and writes the frame line that wakes the
   window. It holds back once three pictures are out, and counts the window
   as not looking, so decoding rests as it does for the CPU's pictures,
   when they've all been out for 250 ms. A decoder let go, or a stream
   that changes size, makes the worker tell the window to forget its
   buffers.
6. `sync_call_video` takes the newest picture (`Frames::take_gpu`), imports
   its buffer into Rune once (`DmabufBuffer::from_planes`), and pushes it
   to the stream's `NativeSurface`, turned as the sender says. Rune converts
   NV12 to RGB and scales it on the GPU as it draws the tile
   (`El::native_surface`). Once Rune has read the picture, or dropped it
   unread for a newer one, the window tells the worker, which gives the
   buffer back to the decoder. The Stream tab names the engine, such as
   `VA-API (renderD128 (iHD))`.

## Still on the CPU

- Video in a GPU-drawn window whose GPU doesn't decode the stream's codec
  in hardware, or whose driver fails the probe, decodes with libwebrtc's
  dav1d and FFmpeg and FFmpeg's HEVC decoder as before, until those paths
  go. VP8 always does.
- Cameras in calls, Go Live's capture and encoders (x264 and FFmpeg's
  GPU encoders), and video files.
- Windows, macOS, Android and iOS, which have no GPU decoding yet.

## Known gaps

- cros-codecs' H264 decoder holds pictures back until its picture buffer is
  full, ignoring a stream's `max_num_reorder_frames`, so a stream whose
  pictures come in bursts shows the newest of each burst. Discord's clients
  send a picture buffer of one, which this doesn't touch.
- nvidia-vaapi-driver allocates a surface's memory only when it's decoded
  into, so the probe's test export fails and NVIDIA GPUs decode on the CPU.
- On a machine with two GPUs, video decodes on the one the window draws
  on; one whose GPU decodes nothing doesn't borrow the other's decoder.
