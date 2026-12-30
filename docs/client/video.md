# Video on the GPU

Video is meant to stay on the GPU from decoder to screen, and from capture
to encoder: AV1, H265 and H264 decoded and encoded only in hardware, a GPU
without a codec not offering it, and VP8 and VP9 decoded in hardware where the GPU
has them. On Linux and Windows x64, watched Go Live streams decode that way
today, and nothing decodes them on the CPU but VP8 on Windows: a stream
nothing here decodes plays only its sound. On Linux the cameras in Discord
calls decode that way too ([everyone else's
cameras](#everyone-elses-cameras-on-linux)), with VP8 on the CPU where the
GPU has no decoder for it, and so do [video files](#video-files-on-linux) in
chat, with the CPU for what the GPU can't take. What still runs on the CPU is listed under
[Still on the CPU](#still-on-the-cpu).

[`crates/icebreak-media-hw`](../../crates/icebreak-media-hw) holds what isn't
tied to a service:

- `Capabilities`: what one GPU decodes and encodes, per codec, and the
  codecs to offer in each direction.
- `GpuFrame`: a decoded picture as GPU memory. On Linux it is a DMA-BUF
  (`DmabufFrame`): the buffer's planes as file descriptors, its DRM format
  and modifier, and a hold that gives the buffer back to the decoder when
  the window has drawn it. On Windows it is a slice of the decoder's
  Direct3D 11 texture array (`win::D3d11Frame`), which is copied into a
  shared texture for the window.
- `HwDecoder` and `HwEncoder`, one per codec and GPU.
- `display`: whether the window draws with the GPU, and on which render
  node or adapter. `display::unavailable` gives the reason video can't run one way,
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
   has no decoder: see step 3.
3. The worker probes the node (`probe`: the driver's profiles and
   entrypoints, VLD to decode and EncSlice to encode, then a 256×256 and a
   256×64 test surface exported as DMA-BUFs; a driver that can't export
   decodes nothing, and one whose NV12 modifiers the window doesn't import
   decodes nothing for it). The worker tells Discord it decodes those of
   AV1, H265, H264, VP9 and VP8 the GPU has, most wanted first. The probe
   also logs which of them decode 10-bit (`Capabilities::ten_bit`: HEVC Main
   10, AV1 and VP9 Profile 2), from the profiles' surface formats and a P010
   test surface the window can import; Discord's codec lists say nothing of
   depth, so it isn't declared. With none, or
   no GPU to probe, it declares no video codec, plays only the sound, and
   reports `Undecodable`: the tile says "This stream's video can't be
   decoded on this computer" (`tile_view::watch_status`). The tested Intel Gen12 GPU decodes
   all but VP8. Icebreak disables VP9 on NVIDIA because its driver parses each
   VP9 frame's header again, with one GStreamer parser for the whole
   process, for what NVDEC wants beside VA-API's parameters, and its
   pictures drift from the first inter frame. Before a display opens on
   NVIDIA's driver, `cuda::start_first` starts CUDA, once a process: the
   driver starts it from its ELF constructor, under the dynamic loader's
   lock, and another thread starting it at the same moment would leave
   each waiting on the other's lock and hang the process.
4. `VaapiDecoder` gives complete access units to FFmpeg on the selected
   VA-API display. It restores missing AV1 OBU sizes and trims H264 and
   H265 padding. Only hardware 4:2:0 frames are accepted: NV12, or P010 for
   10-bit video. Each surface is exported once per pool as a DMA-BUF with
   explicit plane modifiers, and each buffer says its colours (see [HDR and
   10-bit streams](#hdr-and-10-bit-streams)).
   The worker retains the FFmpeg frame until the window releases it.
   A change of size, depth or colours retires the old buffer IDs, even when
   the driver recycles a surface number. An NV12 layout Rune cannot import
   stops hardware decoding; a P010 one fails only that stream.
5. The worker sends each buffer's descriptors once over `SCM_RIGHTS`, then
   only its id per picture, and writes the frame line that wakes the
   window. It holds back once three pictures are out, and counts the window
   as not looking, so decoding rests, when they've all been out for
   250 ms. A decoder let go, or a stream that changes size, makes the
   worker tell the window to forget its buffers.
6. `sync_call_video` takes the newest picture (`Frames::take_gpu`), imports
   its buffer into Rune once (`DmabufBuffer::from_planes`), and pushes it
   to the stream's `NativeSurface`, turned as the sender says, with its
   colours where they are HDR or the picture is 10-bit. Rune
   ([vendored](../building.md#dependency-sources)) takes the picture's
   two planes as an R8 and an RG8 texture, or R16 and RG16 for P010: on
   Intel it imports the buffer as one image and copies each plane out on
   the GPU; on NVIDIA, whose one-image import reads the chroma wrongly, it
   imports each plane as an image of its own, at its own modifier, and
   samples them where they are. It converts to RGB and scales on the GPU as
   it draws the tile (`El::native_surface`). Once Rune has read the picture, or
   dropped it unread for a newer one, the window tells the worker, which
   gives the buffer back to the decoder. The Stream tab names the engine,
   such as `VA-API (renderD128 (iHD))`.

A Matrix call on the Rust engine receives its streams itself, so a watched
share decodes the same way in the program's own process:
`GpuWatch::for_window` opens a socket pair whose window end the share's
`Frames` keeps, and the share's decoding thread sends its pictures over
the other.

### HDR and 10-bit streams

A 10-bit stream decodes into P010 and stays on the GPU the same way. No
picture is read back or converted on the CPU. `signal.rs` takes each
picture's colours from its stream:

- PQ (SMPTE ST 2084) or HLG, at any depth: HDR, of the matrix, primaries and
  range the stream says, BT.2020's where it says none. A PQ picture's peak is
  the content's (MaxCLL), else the mastering screen's, else the last one
  said; a stream may give it with its keyframes only.
- Other 10-bit video: SDR, of the matrix and range the stream says, BT.709's
  where it says none.
- 8-bit SDR: BT.601 of video's range, whatever it says, as Discord's streams
  are sent.

SDR numbers are drawn as they are, with no curve undone (`colours.rs`): a
sender makes them from a screen's own sRGB, so BT.709's curve would lighten
the dark ones.

On Linux, Rune's pass tone maps an HDR picture to SDR as Icebreak's share
tone maps an HDR screen ([HDR screens](#hdr-screens)), so a watched and a
shared picture look alike: light up to 0.9 of SDR white (203 cd/m²) is shown as it is, and
what is brighter rolls off along a shoulder that reaches white at the peak,
or 1000 cd/m² where nothing says. The sharer's own tile of an HDR screen,
the captured buffer itself, goes through the same curve.

H264 High 10, 12-bit video and 4:2:2 or 4:4:4 don't decode into a picture
the window shows. The driver has no profile for them or the surfaces come
out as neither NV12 nor P010, and nothing decodes them on the CPU: the tile
says "This stream's video can't be decoded on this computer", and the log
names the format. Only the stream's keyframes are tried again, so one that
changes to something the GPU decodes shows again.

## Watching a stream on Windows

Windows x64 decodes H264, H265 and AV1 on the GPU and hands the window its
pictures in shared textures, with no pixel on the CPU. VP8 decodes on the
CPU with libvpx, and Windows ARM64, which the vendored FFmpeg isn't built
for, decodes everything there ([Still on the CPU](#still-on-the-cpu)).

1. Once Rune has made its Direct3D 12 device, `gpu_pictures::note_display`
   records the adapter it's on (`rune::native_surface::windows::adapter_luid`).
   Under the CPU renderer it records none.
2. `Worker::watch` makes the shared memory the pictures are named in
   (`icebreak_media_hw::win::Receiver`, backed by the page file under a name
   of its own), writes the adapter into it, and gives the worker its name in
   the job.
3. The worker makes a Direct3D 11 video device on that adapter and asks the
   driver which of H264, H265 and AV1 it decodes (`win::probe`: the profile
   listed, with a decoder configuration for NV12, and for 10-bit H265 and
   AV1 for P010). It tells Discord it decodes those, most wanted first, then
   VP8. A machine whose GPU decodes none, or whose window draws on the CPU,
   declares VP8 alone. A stream in a codec nothing here takes plays only its
   sound, and the tile says "This stream's video can't be decoded on this
   computer", or under the CPU renderer "Video needs the GPU renderer" with
   where to turn it on.
4. `win::D3d11Decoder` gives complete access units to FFmpeg's decoders with
   their D3D11VA acceleration (`win/decode.c`), and takes nothing they would
   decode on the CPU instead. Only 4:2:0 at 8 and 10 bits is accepted.
5. Each picture shown is copied on the GPU from the decoder's texture array
   into a shared NV12 or P010 texture (`win::Sender`), and the worker waits on
   a Direct3D 11 fence for the copy to finish before it hands the picture
   over, so the window never waits on the worker's work and never reads half
   a picture. A picture of odd width or height loses its last column or row,
   which these textures can't hold.
6. The shared memory holds four slots (`slots.rs`), each naming a texture and
   saying whose turn it is. The worker writes a free one, or else the oldest
   the window hasn't taken, whose picture is dropped: it never waits, and the
   newest picture wins. `sync_call_video` takes the newest (`Frames::take_gpu`),
   frees any older, and pushes it to the stream's `NativeSurface` as a
   `SharedTexture`, turned as the sender says and with its colours. Rune
   copies it on its own Direct3D 12 device, then releases it (`on_release`,
   or at once if a newer picture replaces it undrawn), and only then does the
   worker write that texture again. While the window holds all four, pictures
   are dropped. A picture left untaken for 250 ms means nothing shows the
   stream, and after five seconds of that decoding rests, as on Linux.
7. A driver reset, or a window that now draws on another adapter, ends the
   decoder and its textures; the next keyframe starts them again. A worker
   that ends takes its textures with it, and the window keeps the picture it
   last copied.

The Stream tab says "D3D11VA on the GPU", names the adapter, and says the
pictures reach the window in GPU buffers.

Every picture says its colours, taken from its stream as on Linux (see [HDR
and 10-bit streams](#hdr-and-10-bit-streams)). HDR is
tone mapped to SDR by Rune's Direct3D 12 shader, whose curve is BT.2390's,
not the shoulder Icebreak's share and Rune's Vulkan shader use: a watched
HDR stream looks a little different on Windows from on Linux.

## Capturing the screen on Linux

In a Wayland session the `screencast` feature of `icebreak-media-hw` takes
a screen or window through the system's own APIs, without libwebrtc
(outside one, X11 gives it: see
[X11 and the test pattern](#x11-and-the-test-pattern)):

1. `Portal::pick` asks the screen cast portal (ashpd, over D-Bus) for one
   screen or window, the cursor drawn in or left out; the portal's dialog
   picks it and opens a PipeWire remote that has only its stream.
   A cancel within 400 ms is the desktop's own, as no person saw a dialog,
   and a screen alone is asked for then: xdg-desktop-portal-wlr without a
   chooser set passes over slurp, which picks screens, when windows are
   asked for too. When the portal gives nothing, `Unpicked` tells why, and
   `icebreak-media`'s `screen_pick` words it for the error dialog: no portal,
   a picker that never opened, or one that failed, each with what to do. A
   person who closes the dialog gets no error. Its own error is in the log.
   Asked for another screen during a share, the same one stays shared, and
   the dialog says why just the same.
2. `Stream::connect` takes that node's pictures on a thread running
   PipeWire's loop (the `pipewire` crate). It offers XRGB8888, ARGB8888,
   XBGR8888 and ABGR8888, and their 10-bit forms (XR30, AR30, XB30, AB30),
   as DMA-BUFs in the modifiers the encoder imports (`capture_formats`:
   Intel's Y and X tiling and rows; rows on other drivers), each a choice
   the compositor fixates, as PipeWire's DMA-BUF negotiation goes; then the
   8-bit formats in shared memory, which a compositor takes only when it has
   no DMA-BUF to give. Each 10-bit format is offered twice: first asking the
   compositor to say its transfer and primaries, then without.
3. Each buffer the compositor fills stays dequeued while it's held: only
   the newest waits for the encoder, and one it replaces, or one the
   encoder lets go of, goes back to the compositor. A DMA-BUF's files are
   copied once per buffer, so the encoder's import of it stays valid.
   Buffers that carry only the cursor, or are marked damaged, go straight
   back. With every buffer held the compositor has none to draw into and
   captures nothing, so the capture asks for five (`pod::POOL`):
   xdg-desktop-portal-wlr gives two unless asked. The window holds two, the
   picture it draws from until the next replaces it and that next one; the
   share holds the newest, and one waits for it. Where the compositor gives
   fewer than four, the window gets a copy instead (`Stream::lends`).
   At each of its frames the share waits up to a frame's time for the next
   picture (`picture_wait`): the compositor's clock and its own drift apart,
   and one that only looked would lose pictures. The compositor may still
   give fewer than asked: xdg-desktop-portal-wlr no more than its `max_fps`.
   The Stream tab's Frames sent says how many went out in the last second.

### HDR screens

Viewers see an SDR picture of an HDR screen: a capture in PQ is tone mapped
as it's converted, on the GPU, from the captured DMA-BUF (Vulkan Video's
`tonemap.wgsl`; an SDR capture goes through the pass without it). Light up
to 0.9 of SDR white (203 cd/m², ITU-R BT.2408) is shown as it is, BT.2020's
primaries become BT.709's, and what's brighter rolls off along a shoulder
that reaches white at the content's peak (the output's, or 1000 cd/m² where
unknown), scaling all three channels together so the hue stays. A Windows
share on the card follows [the same curve](../discord/go-live.md#sharing-on-the-graphics-card-on-windows),
counting from the SDR white Windows gives.

Every captured buffer says its colours (`DmabufBuffer::color`), decided once,
when the format is negotiated (`screencast/colour.rs`):

- Where the compositor says the format's transfer, that stands: PQ is tone
  mapped, anything else isn't. HLG isn't tone mapped, and is logged.
- Where it says nothing, a 10-bit DMA-BUF of a whole screen is taken for PQ
  if that screen shows HDR: compositors such as Hyprland send an HDR
  screen's PQ without a label. The screen is the output the portal's pick
  matches, by name, else by place and size, else by pixels where every
  output of that size agrees, and it shows HDR where the Wayland color
  management protocol (`wp_color_manager_v1`) describes it as PQ
  (`screencast/wayland.rs`).
- Anything else is SDR: an 8-bit capture (a compositor that converts for the
  screencast, as KWin does, sends SDR in 8 bits), a window, shared memory, a
  compositor without color management, or an output that can't be told
  apart. The log says which and why.

A camera is a PipeWire node too. `cameras` lists the nodes the session
manager makes for V4L2 and libcamera devices (`Video/Source`, role
`Camera`), each by its node name, which lasts across restarts. A stream
whose `Offer` names a camera's size asks for NV12, YUY2 or I420 in
shared memory: between half and all of that size at no less than half its rate
first, then smaller or slower, then any size. A webcam fills its buffers
from USB in system memory, so the one copy to the GPU is the upload below.
`TestCamera` films the test picture as such a node.

Discord's share runs this in its stream worker (`stream_worker::gpu_share`),
which sends to Discord's stream server. A Matrix call on the Rust engine
sends its own frames, so its share runs it on a thread of the program
(`call_share` in `icebreak-media`) and hands each frame to the call. Both
hand the window the captured DMA-BUFs over a socket pair, which the share's
tile shows as a watched stream's (`call_video::take_stream`), or a small copy
scaled and read back on the GPU where the window can't import them.
`shares_the_test_screen_into_the_call_and_previews_it` shares the test
screen through `call_share`, made on the first GPU that encodes H264.

A DMA-BUF goes to `VaapiEncoder::encode` as it is. A picture in shared
memory goes to `VaapiEncoder::encode_shared`, which copies it into a VA
surface once, RGB or a camera's YUY2, NV12 or I420, then converts and
encodes it the same way: the one copy a compositor without DMA-BUFs leaves.

## Encoding on Linux

A share encodes on a GPU, through Vulkan Video or VA-API, or not at all:
nothing encodes a screen on the CPU. `share::engines` lists the encoders
that can, in the order a share tries them:

1. Vulkan Video on the GPU the window draws on, or VA-API there where
   Vulkan Video doesn't encode;
2. the same on each other GPU, which imports the capture's buffers in a
   format both GPUs take: one the window imports, or rows when the window
   didn't say, which every GPU makes. An integrated GPU doesn't encode for
   a discrete one, whose memory it can't read (`vulkan::integrated`,
   below).

VA-API is asked of a GPU whose Vulkan Video encodes only when that encoder
fails to open (`share::open`): loading a second driver costs a few hundred
milliseconds. NVIDIA's VA-API driver, which only decodes, is never asked,
nor is any GPU while `LIBVA_DRIVER_NAME` names it: starting it starts CUDA,
most of a second and some 30 MiB for nothing. The probes ask each driver
without making a device, on one Vulkan instance (`vulkan::keep`) that the
share holds until its encoder has opened, so the drivers load once. The
worker reports what it found (`Report::Engines`), and the window keeps it
for the next share from the same window GPU, which starts without asking
again; a share that ends in an error forgets it.

With no window GPU (the window draws on the CPU, or "Encode streams with
the GPU" is off), every GPU is tried in turn. Each engine says which
codecs it encodes and which formats and modifiers it imports. The capture
offers the compositor the first engine's formats, and the share opens the
first engine that takes the format the compositor chose and the codec
Discord picked (`share::open`), logging each that fails. The log says the
order (`encoders for the share`), each GPU or API left out and why, and
the one that opened (`encoding the share`, with its engine and codec); the
Stream tab names the engine, such as `Vulkan Video (renderD129, NVIDIA
GeForce RTX 4090)`. With none, the share ends saying hardware video
encoding isn't available. A window that can't import the buffers the
share encodes previews a copy the encoder scales on the GPU and reads back.

Go Live shares a screen the portal picks this way
([Go Live](../discord/go-live.md)); the fake Discord decodes the first
keyframe it receives, in H264, H265 or AV1, which `goes_live_from_the_gpu`
checks the colours of, in each codec each encoder encodes; it adds VA-API
on a GPU whose Vulkan Video encodes too, which a share asks only when
Vulkan Video fails.
`scripts/test-fake-discord` runs it once for each GPU, with the VA-API
driver its kernel driver goes with and ANV's encoder on, and fails unless
that GPU encodes a share; `ICEBREAK_TEST_GPUS` names the render nodes to
test instead.

### VA-API

`VaapiEncoder` encodes H264 from a screen capture's DMA-BUF through the
GPU's VA-API driver, with no pixel on the CPU:

An HDR screen can't go this way: video processing tone maps HDR10 video in
P010, not an RGB screen. A PQ or HLG buffer fails the share, and a screen a
compositor gives only in 10 bits finds no format offered; both say that
only Vulkan Video shares such a screen.

1. `prime::import` hands the captured buffer to the driver as a DRM PRIME
   surface: one plane of XRGB8888, ARGB8888, XBGR8888 or ABGR8888 with an
   explicit modifier, imported once per buffer (`Converter` keeps the last
   eight a capture cycles through).
2. Video processing (VideoProc, `Converter::convert`) turns it into BT.601
   NV12 of video's range (what a viewer takes a stream that doesn't say to
   be, and what libyuv gives the CPU's encoders off Linux), scaled to the stream's size, in the top left of
   a surface of the encoder's pool, whose size is the stream's rounded up
   to whole 16-pixel blocks.
3. FFmpeg's H264 VA-API encoder supplies NV12 surfaces on the same display.
   The converter writes directly into each surface before FFmpeg submits
   it to the driver. The encoder uses no B frames and sends an IDR on
   request or after 360 frames. Only compressed bytes return to the CPU.

Intel's iHD encodes H264 and H265, but not AV1, and a share drives H264
through it; NVIDIA's VA-API driver encodes nothing.

### Vulkan Video

`VulkanEncoder`, behind `icebreak-media-hw`'s `vulkan` feature, encodes AV1,
H265 and H264 with `VK_KHR_video_encode_av1`, `_h265` and `_h264` through
vulkanalia's bindings (ash's last release predates AV1 encode), on the
Vulkan device whose render node is the GPU's (`VK_EXT_physical_device_drm`).
`codec.rs` holds what the codecs share; `h264.rs`, `h265.rs` and `av1.rs`
each fill in its profile, parameters, rate control and picture information.

`settings.rs` holds what a share asks of the driver, the same for every GPU,
with a level or a mode only ever one the driver says it has:

- the first quality level. NVIDIA counts five to seven; the higher ones take
  up to three times as long for a gain too small to see;
- low latency tuning, not ultra low, which NVIDIA takes about twice as long
  over, with bigger keyframes; and the desktop content hint;
- variable bitrate capped at the target, or constant where the driver has no
  variable one, or else the driver's own rate control;
- a 250 ms buffer, half full at the start. A keyframe asked for as a link
  narrows must fit the queue in front of it, and NVIDIA's bursts at 250 ms
  are about the size NVENC's are at 500;
- for AV1, no quantizer index under 8. NVIDIA (620.85.02) can write a key
  frame at index 1 that no decoder reads, and the lowest indices add bits to
  what already looks the same.

`testing/measure_vulkan_encode.py` compares other settings with these
([measuring](../measurements/README.md#the-vulkan-video-encoder)).

1. Each captured buffer is imported once as an image of its DRM modifier
   (`VK_EXT_image_drm_format_modifier`, `VK_EXT_external_memory_dma_buf`),
   its memory the buffer's; the last eight a capture cycles through stay
   imported. `capture_formats` lists the formats and one-plane modifiers
   the driver samples from an imported DMA-BUF. The compute queue takes
   each from the compositor's (the foreign queue family) and gives it back
   after.
2. A compute pass (`convert.wgsl`, compiled to SPIR-V at build time by
   Rune's WGSL compiler) samples it to the stream's size and writes BT.601
   NV12 of video's range into a buffer (a PQ capture tone mapped on the
   way, as [HDR screens](#hdr-screens) says), the columns and rows past the
   picture repeating its edge to whole 16-pixel blocks; a copy puts the
   planes in the encoder's input picture. A semaphore hands that to the
   encode queue.
3. The encode queue encodes it: Main profile, each picture after a
   keyframe predicting from the one before, at the bitrate asked, changed on
   the next frame without a keyframe; a keyframe every 30 seconds and whenever
   Discord asks, each after the parameters the driver writes: H264's SPS
   and PPS (CABAC, one slice), H265's VPS, SPS and PPS (one slice segment,
   the largest coding and transform blocks the driver offers, the previous
   picture named in each slice's short-term reference set), or AV1's
   sequence header OBU (the previous frame as the first reference name the
   driver takes for one reference). H264 and H265 code whole 16-pixel
   blocks and crop them in the SPS; AV1 codes the stream's own size, as
   decoders show an AV1 frame whole. A query says where the picture is in
   the bitstream buffer, the one thing read back.

A picture in shared memory is copied into images once, then converted the
same way: a screen's RGB; a camera's YUY2 as an image of two bytes a
pixel, which the pass reads as luma and, by column, U or V; NV12 as a
luma image and a half-size chroma one; or I420 as three images. Discord's
preview is the same pass writing RGBA, and so is a camera's self-view,
`preview_uploaded`: the last picture uploaded, scaled to its tile and read
back through a buffer kept while the tile's size stays. VA-API does the
same through VideoProc.

NVIDIA's driver encodes AV1, H265 and H264 through Vulkan Video (an RTX 4090
on 620.85.02); Mesa's ANV encodes H265 and H264 on Intel only with
`ANV_DEBUG=video-encode` set (a UHD 770 on Mesa 26.3). An integrated GPU can't read a
buffer a discrete GPU made in its own memory: the import succeeds, but the
kernel refuses the first submission that reads it, after retrying for
seconds, and the device is lost, so `vulkan::integrated` tells such a pair
apart for `share::engines`.
`encodes_each_codec_from_each_gpu` encodes the test screen in each codec
each GPU's Vulkan driver encodes, from a picture made on each GPU, and
decodes it with ffmpeg to check its size and colours;
`encodes_a_cameras_pictures_on_each_gpu` does the same from YUY2, NV12
and I420 in shared memory, and checks the self-view's colours.

## Cameras on Linux

The app films its cameras through PipeWire (`camera/pipewire.rs` in
`icebreak-media`), as the nodes above, and hands each picture on as the
camera filmed it (`Camera::open_raw`), on the camera's own thread. A call's
camera encodes in H264 on a GPU (`camera::gpu`): `Encoders::find` asks the
GPUs which encode it, without making a device, before the camera opens, and
a computer with none says so in the error dialog (`NO_CAMERA_ENCODING`);
the encoder itself opens on the camera's thread, as VA-API's stays on the
thread that made it. Each picture is uploaded once, scaled to the call's
size and encoded there, and the self-view is the same upload scaled to its
tile and read back, mirrored. The test pattern goes the same way, as I420.

Go Live from a camera takes the portal's place in the GPU share
(`gpu_share::Casting::camera`): the camera's stream is what's cast, its
pictures are encoded as a compositor's in shared memory are, and both the
window's preview and Discord's are read back from the upload. A share
switches between a camera and a screen without ending.

A Matrix call on the Rust engine sends its camera in simulcast layers
(`camera::gpu_layers`): the picture is uploaded once, and each layer
someone watches is scaled from that upload and encoded on the same GPU, an
encoder per layer (`linux::simulcast` in `icebreak-media-hw`). On Vulkan
the encoders share a device and a queue, so the upload's barrier covers
each layer's scaling; on VA-API they share a display, and VideoProc scales
the one uploaded surface into each layer's. The self-view is the same
upload read back. A Matrix call on libwebrtc sends its camera through
LiveKit, which takes I420: libyuv converts YUY2 and NV12 to it on the CPU
(`pipewire::to_i420`).
`a_call_camera_encodes_on_a_gpu` films a PipeWire test camera in each
format through the call's encoder, and
`a_call_camera_encodes_its_layers_on_a_gpu` through the layered one;
`encodes_a_cameras_layers_from_one_upload_on_each_gpu` encodes three
layers from YUY2 and NV12 on each GPU and decodes each with ffmpeg.

## Everyone else's cameras on Linux

A Discord call's cameras decode in a worker of their own, `Job::Cameras`
(`stream_worker/cameras.rs`, started by `camera_worker.rs`), not in
Icebreak's process: NVIDIA's VA-API driver holds over 100 MiB from the moment
it opens, and in the worker that memory goes with the process. The worker
takes the window's GPU and socket as a watched stream's does, probes what the
GPU decodes and says so (`Report::Decodes`: of AV1, H265, H264, VP9 and VP8,
most wanted first), then reads the cameras' frames from its standard input as
`camera_wire.rs` lays them out, bytes as they are rather than JSON lines. It
keeps a VA-API decoder for each camera, all on one display, each starting
from a keyframe, and sends each picture over the one socket as a stream of
its sender's user id (`FrameSender::send_in`, `FrameReceiver::stream`): each
stream has its own limit on the pictures the window holds, so a camera the
window doesn't take never stalls another. Each camera's `Feed` takes its
pictures from that stream (`Feed::set_gpu_frames`), and the call's tile draws
them on a surface as a stream's are.

The call asks the worker what the GPU decodes before it connects, once a
process for the window's GPU (`camera_decodes`), and offers Discord those
codecs, then VP8 last where the GPU has no VP8 decoder, so each sender picks
one of them and one that can send AV1, H265 or H264 never sends VP8.
`icebreak-discord-voice` starts a worker at the first keyframe of a camera
that shows (`discord_video/gpu_cameras.rs`), tells it to let go of a camera
gone from sight, and ends it two seconds after none showed. VP8 the GPU
doesn't decode (Intel's iHD on Gen12 has no VP8 decoder; NVIDIA's driver
does) decodes on the CPU with libvpx, one thread for each camera, into the
feed's pixels at the tile's size (`discord_video/cpu_cameras.rs`). A camera
in a codec nothing here decodes, as from a sender that insists on VP9 to a
computer whose GPU doesn't decode it, marks its feed undecodable
(`Feed::set_undecodable`), and its tile says "This stream's video can't be
decoded on this computer." A window that draws on the CPU offers only VP8,
which the CPU decodes.

A camera is asked for, and decoded, only while someone sees it
(`sync_call_video`): its tile or the corner picture is drawn and Rune reports
it on screen (`on_visible`, `CallVideoUi::cameras_visible`), the window is
open and no page covers it, or the person is popped out. That holds for every
kind of call: a Matrix call pauses a camera out of sight the same way.

`each_camera_reaches_the_window_as_its_own_stream` decodes two cameras at
once on each GPU `LIBVA_DRIVER_NAME` names (but NVIDIA's), and
`a_camera_in_a_call_decodes_on_the_gpu` runs a call with a camera against the
fake Discord through the camera worker, once for each GPU.

## Video files on Linux

A video attached to a message (MP4, MOV, WebM or MKV) plays in the stream
worker (`Job::Play`, `video_player`), which ends when playing stops and takes
the driver's memory with it. Where the window draws with a GPU, the pictures
decode there through VA-API and reach the window as DMA-BUFs, as a watched
stream's do, each with the time it shows at:

- `native/video.c` demuxes with FFmpeg as the file downloads, moves in it and
  decodes its sound, for both decoders. For the GPU it hands over the
  pictures' packets (`video_packets.c`), which `VaapiFileDecoder` gives to
  FFmpeg's VA-API decoders, set up by the file's own parameters. Every
  picture comes out, in display order, however the file reorders them.
- Play waits for nothing new. The CPU decodes the first picture alone; then
  the driver opens on a thread of its own (NVIDIA's takes half a second or
  more) while the CPU plays on. Once it says it decodes the codec and depth, the GPU takes over:
  at once, from the keyframe before, where that is little to decode again (up
  to 200 million pixels) and what the CPU showed is left out; else from the
  next keyframe, after the CPU's pictures before it. A video with one
  keyframe that the driver opens too late for stays on the CPU until moved
  in. HEVC, which nothing here decodes on the CPU, waits for the GPU.
- Colours are the file's: its matrix, range and transfer, and BT.709 for HD
  or BT.601 below it where it names no matrix. HDR is tone mapped as a
  watched HDR stream is. The window turns the picture as the file's display
  matrix says.
- The CPU decodes what the GPU can't: a codec or depth it lacks (VP9 on
  NVIDIA, VP8 on Intel's Gen12, 10-bit H264), 4:2:2, 4:4:4 and transparency,
  a window drawing on the CPU, or a GPU whose pictures the window doesn't
  import. A driver that fails partway hands back to the CPU, which goes on
  from the same time. A video nothing can decode, such as HEVC on a GPU that
  doesn't take it (NVIDIA takes none under 144 pixels high), says Icebreak
  can't play it.
- While nothing shows the video for half a second (scrolled away, Settings or
  the image viewer over it, or a window the system stops drawing), no picture
  is decoded and the sound plays on; shown again, the pictures take up where
  the sound is. A window that only lost focus still shows it.

GIF-like videos, posters and thumbnails decode on the CPU.
`video_player/pictures/gpu/tests.rs` holds the GPU's pictures, their times and
order against the CPU's and FFmpeg's on each GPU, and
`gpu_pictures/video_tests.rs` checks their colours as drawn.

## X11 and the test pattern

Outside Wayland a share takes the X server's pictures (`linux::x11`): the
server writes each into memory shared with it (MIT-SHM, a memfd handed
over with `shm_attach_fd`), a window's from Composite's copy of it, and the
cursor is drawn in from XFixes' image. The share lets go of each picture
before it takes the next, since X11 gives it again when asked, so one
segment of the screen's size does; a picture still held keeps its segment
unwritten, and the next goes into another. The share
(`gpu_share::Casting::open`) encodes those pictures as a camera's,
uploaded once to the GPU, as XRGB8888. The test pattern, and the test
pattern camera's bars, are made the same way, in memory, and encoded on a
GPU; where no GPU encodes a share, nothing is shared. DRI3, which would give the server's
pictures as DMA-BUFs, isn't used yet.

## On a phone

The stream worker runs on a thread there
([Go Live](../discord/go-live.md)).

On Android, a watched stream decodes with the phone's hardware, through
`MediaCodec` (`icebreak-media-hw`'s `android`):

- It offers the codecs the phone reports a hardware decoder for
  (`MediaCodecList`, `isHardwareAccelerated`), and VP8 in libvpx on the CPU
  where there is none. No other codec decodes in software. An emulator has
  only software decoders, which tests allow with
  `ICEBREAK_ANDROID_SOFTWARE_VIDEO`.
- Each picture is rendered into an `AImageReader` and left for the window as
  its AHardwareBuffer, with the decoder's crop and colours and the sender's
  orientation. Rune imports it into Vulkan and converts it there
  (`gpu_pictures/android.rs`): no pixel passes through the CPU. A phone whose
  GPU can't import a decoder's YCbCr buffers shows none, and the log says why.
  The Android emulator is one: its Vulkan gives them no external format.
- Colours are as on Linux: 8-bit SDR is taken as BT.601 limited, its numbers
  drawn as they are, and HDR is tone mapped.
- Nothing decodes while nothing shows the stream: with the app behind
  another, the call's page left, or settings over it. The codec is let go of
  at once, and a new one starts at the next keyframe.

A stream in a codec the phone can't decode plays its sound, and its tile says
"This phone can't play this stream's video."

Sound files, voice messages, soundboard sounds and plugins' sounds play.
Rune's decoder in Rust reads them (`video/phone.rs`) in FFmpeg's place, a
whole file at a time, so a sound file starts once it has downloaded. One over
64 MiB, or whose samples take over 192 MiB (about nine minutes of stereo at
44.1 kHz), doesn't play. Its controls leave the volume steps to the phone's
volume keys.

On Android, video files play with the phone's decoders too
(`video_player/android.rs`):

- `re_mp4` reads MP4 and MOV, and `matroska-demuxer` WebM, as they download:
  the `ndk` crate has no `MediaExtractor`. `mp4-atom` reads the header of an
  MP4's Opus track, which `re_mp4` doesn't.
- Pictures stay in AHardwareBuffers as a watched stream's do, in the colours
  the file says: BT.709 for HD and BT.601 below it where it names no matrix.
  The sound decodes through `MediaCodec` into the player's queue.
- While nothing shows the video (scrolled out of the conversation, another
  page, settings or the image viewer over it, or the app behind another),
  nothing decodes: the codecs are let go of and playing waits, then goes on
  from where it was. Paused, decoding stops once a few pictures are queued.
- A video the phone has no decoder for says "This phone can't play this
  video."

iOS has no hardware decoding yet: video files don't play there (a click says
"Videos can't play on phones yet." and downloads nothing,
`video_player::PLAYS_VIDEOS`), a watched stream plays its sound, and VP8's
pictures decode on the CPU.

Also on Android, a shared screen encodes on the phone's hardware, H265 or H264
as its viewers decode (`SurfaceEncoder`): the system draws the screen on the
encoder's surface, and only the encoded frames reach Icebreak
([Go Live](../discord/go-live.md#on-android)).

## Still on the CPU

- Watched streams on macOS and Windows ARM64 decode with libwebrtc's dav1d
  and FFmpeg, FFmpeg's HEVC decoder and libvpx VP8, and on Windows x64 VP8
  alone, with libvpx (`stream_worker/cpu_watch.rs`).
- Off Linux, cameras in calls, and Go Live's capture and encoders (x264 and
  FFmpeg's GPU encoders, `stream_worker/cpu_share.rs`), but for a phone's screen,
  and a screen or window Windows x64 shares with NVENC, which stays on the card
  (`stream_worker/windows_share`).
- Everyone else's camera in a Discord call off Linux, Windows x64 included:
  FFmpeg H264, libvpx VP8 and dav1d (`icebreak-discord-voice`'s
  `discord_video/cpu_cameras.rs`). On Linux, VP8 alone, where the GPU has no
  decoder for it (above).
- Video files (`native/video.c`) off Linux and Android, and on Linux what
  the GPU can't decode ([video files](#video-files-on-linux)).
- A Matrix call's camera on the libwebrtc engine, converted to I420 for
  LiveKit.
- macOS, iOS and Windows ARM64, which have no GPU decoding yet. iOS decodes
  VP8 alone on the CPU ([iOS](../building.md#ios)). Android decodes in
  hardware, and VP8 in libvpx on the CPU where it has no decoder for it
  ([on a phone](#on-a-phone)).

## Known gaps

- The HDR share is tested with a test screen giving known PQ values, not with
  a compositor's own HDR capture.
- A capture's colours are decided when its format is negotiated: a screen
  switched into or out of HDR during a share is seen only when the compositor
  negotiates the format again, or the share restarts.
- SDR white on an HDR screen is taken to be 203 cd/m², whatever the
  compositor draws SDR windows at.
- A compositor that draws HDR into an 8-bit capture without saying so isn't
  tone mapped.
- A watched HDR stream is tested with recordings of known values, not with a
  real HDR sender: Discord's own clients aren't known to send one. The
  window has no HDR output, so HDR is always tone mapped to SDR.
- A VP9 stream carries no transfer curve, so an HDR one shows as SDR.

- NVIDIA decodes no VP9: nvidia-vaapi-driver's pictures drift (step 3),
  and its Vulkan driver's VP9 decoder (`VK_KHR_video_decode_vp9`) isn't
  used yet. Discord sends such a viewer another codec.
- Windows decodes no VP9 on the GPU, and its GPU decoding has not been run
  on real Windows: Wine, where it is built and tested, has no video device.
- On a machine with two GPUs, video decodes on the one the window draws
  on; one whose GPU decodes nothing doesn't borrow the other's decoder.
