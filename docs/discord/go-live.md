# Go Live

Sharing a screen or window with its sound on Discord, and watching others'
streams. The rest of Discord is in [the Discord docs](README.md).

Go Live streams come through Discord's gateway: op 18 starts sharing, op 20
watches someone, op 22 pauses and op 19 ends either. Discord answers with
STREAM_CREATE, naming the RTC server, then STREAM_SERVER_UPDATE with an
endpoint and token. The stream gets a voice connection of its own to that
server, reusing the call's voice session id; a stream waits for that id too,
if this account's voice state arrives after both answers. `icebreak_discord_proto::stream` names
streams by key (`guild:{server}:{channel}:{user}`) and
`Discord::{go_live, watch, end_stream, pause_stream}` run the signalling. Voice
states carry `self_stream`, which shows as a LIVE badge beside the person.
Sharing starts from the call's controls or from the voice panel's Share
button, which works wherever the window is; the panel says when the stream
is live and stops it. A click on someone's tile watches their stream, which
then shows large in it; someone who films as well has a second tile for the
stream. A call watches any number of streams at once (`voice::State::watching`),
each with its own connection, worker and sound, by the rule of Discord's
client (`STREAM_WATCH`'s `allowMultiple`, `Application::watch`): watching
a stream while none or one other is watched takes that one's place, and
shows the new one large; Shift and a click on a tile, or the eye with a
plus beside a tile's Watch stream (Start watching multiple streams, offered
while another stream is watched), watches it beside the others, and once
two or more are watched every next one goes beside them. Start watching
multiple streams leaves what's large as it is; a click on a tile shows its
stream large. Each watched stream stays in its own tile of the grid, the
size of the others, with its own Stop watching; stopping the one shown
large shows the grid again. Discord's client has no control that watches
every stream at once, so Icebreak has none. A stream watched in place of
another starts large, however watching began, and stays watched in its tile
after a click beside it. While the call is off screen, the large tile's
stream or camera, or else the stream watched last, or this account's own,
shows in a corner, as Discord's picture in picture does
(`VideoSpeakerStore.getSpeaker`).

The window looks for a watched stream's pictures only while its tile is in
sight on the stage, or it's the corner's: one scrolled away, hidden under
Hide Members, beside another tile full screen, or off screen gets no
pictures made. After five seconds of that its worker stops decoding as
well, and when the stream shows again it asks for a keyframe (`REST_AFTER`
in `stream_worker`) and decodes from it. Discord's client receives a
watched stream's video while its window shows, wherever its tile is, and
stops all video after the window has been hidden for 30 seconds
(`WindowVisibilityVideoManager`); Icebreak saves the decoding sooner, at
the cost of a keyframe when a stream comes back into sight.

STREAM_CREATE and STREAM_UPDATE name a stream's
viewers in `viewer_ids`; Icebreak keeps them for the stream it shares and those
it watches, and shows them over the stream (`ViewerStack`) and as a count in
the voice panel; a click on it returns to the call. This account's
own stream has a tile of its own, which opens large as others' do, without
watching it through Discord: it shows the worker's preview.

Capture runs in a worker process, `icebreak --stream-worker`, so its buffers take
memory only while sharing; the process exits when sharing stops. Playing a
video file runs there too (`Job::Play`, `video_player`), which also keeps
FFmpeg's reading of files people sent out of the window's process. Its
frames carry their time, which the seek bar shows.
`stream_worker` starts it with one job as a JSON line and reads its reports
back. On Linux it starts `/proc/self/exe`, the running Icebreak, since Icebreak's path
names a deleted file once a rebuild or update replaces it. Frames reach the UI through `frames`, a triple buffer in a memory-mapped
file in the runtime directory. The file is unlinked once the worker opens it.
Windows won't delete a mapped file, so there it's a temporary file that
Windows deletes once both processes close it.

Android and iOS don't let an app start its own program again, so there the
same job (`serve::work`) runs on a thread (`stream_worker::thread`): the job,
the controls and the reports cross channels, and the frames are an anonymous
mapping both sides hold, with nothing copied or written to disk. A thread
can't be killed. A dropped `Worker` tells it to stop and closes its controls,
and the job looks between frames; after 2 s (`STOP_WAIT`) the thread is left
to finish by itself, with a warning. A job that panics fails as a process
that dies does: the same message shows, the warning says `panicked: …`, and
Icebreak goes on. Memory a job frees stays with Icebreak's allocator rather
than going back to the system at once, as a process's does.
`ICEBREAK_STREAM_WORKER=thread` runs a desktop this way, which the tests in
`stream_worker/tests/transport.rs` do. What a phone plays is in
[video](../client/video.md#on-a-phone).

A worker process's standard error goes to Icebreak's log file. If its output
ends without an `ended` report, as when it crashes, the popup says "Screen sharing
stopped unexpectedly." and Icebreak logs a warning, "the stream worker ended
without saying why", with how it exited (`exit="signal=11 (SIGSEGV)"` on Unix,
the exit code on Windows), the job (`share`, `watch`, `play` or `glance`), the
encoder's `engine` and `codec` from the last stats a share reported, and the
picture `size` (or "up to" the job's bounds before one was reported).
`a_worker_that_dies_says_how` runs a worker script that kills itself, through
`ICEBREAK_STREAM_WORKER`, which names the program to start instead of Icebreak.
In a Wayland session, the worker asks the screen sharing portal what to share
itself, and shares it on a GPU (below). Icebreak tells Discord it's live only
once frames flow, so a cancelled dialog shares nothing, and says nothing; a
portal or picker that's missing or fails is
[named in the error dialog](../client/video.md#capturing-the-screen-on-linux). Windows has no such
dialog, and the portal is only on Wayland, so elsewhere, as on Windows and
in an X11 session such as XFCE's, the share menu lists the screens and
windows there are (`stream_worker::shareable`), and the worker captures the
one picked by its id; see the
[Windows guide](../windows-beta.md#go-live-on-windows). On Windows and macOS
libwebrtc's capturers find and capture them. On X11 Icebreak asks the X
server itself (`icebreak_media_hw::linux::x11`, through x11rb): RandR's
monitors are the screens, the window manager's clients
(`_NET_CLIENT_LIST`) the windows, Icebreak's own included, and each picture
comes through MIT-SHM, a window's from Composite's copy of it so what
covers it doesn't show, and goes to the GPU share as a picture in shared
memory. X11 leaves the cursor out of its pictures: XFixes gives its image,
drawn in where it's over what's shared. On Wayland, the portal draws the
cursor into the pictures. Hide cursor when sharing, in Settings → Voice &
Video, leaves it out on both; the worker takes this setting when the
stream starts and keeps it across source switches.
`stream_worker::portal_picks` makes the choice on Linux: `WAYLAND_DISPLAY` set, and
`XDG_SESSION_TYPE` anything but `x11`, as a compositor started from a console
leaves it unset or `tty`. X11 there would capture Xwayland's screen, which is
black.
`captures_a_screen_and_a_window` and `shares_an_x11_screen_on_the_gpu`
capture under an Xvfb of their own; the ignored
`glances_at_the_listed_screens` and `shares_a_listed_screen_and_window`
list, picture, share and switch between a screen and a window, under Xvfb
with a window manager; the latter's comment says what the window needs.
While live, the voice dock's share button switches what's shared without
ending the stream: the worker starts a second capture (on Wayland, through
the dialog again) and keeps sending the first one's frames. When the second one
gives a frame, it replaces the first. If the dialog is cancelled, the first
one goes on. The encoder takes the new size on the same connection.
`ICEBREAK_STREAM_TEST_PATTERN=1` shares moving colour bars instead of a
screen: on Linux, made in memory and encoded on a GPU as an X11 screen is.

On Linux every share is encoded on a GPU (`stream_worker::gpu_share`),
whether or not "Encode streams with the GPU" is on, the test patterns'
too: Linux builds have no x264 and no FFmpeg of their own. In a Wayland session
the worker asks the screen cast portal itself (ashpd) and takes the
pictures from PipeWire as DMA-BUFs, with no picture on the CPU, an HDR
screen's [tone mapped to SDR](../client/video.md#hdr-screens) on the GPU; on X11 the
server's pictures in shared memory are copied to the GPU once, as a
camera's are. The GPU converts, scales and encodes them. It tries Vulkan
Video, then VA-API, on the GPU the window draws on, then on another GPU;
see [encoding on Linux](../client/video.md#encoding-on-linux), which also
says how the log names the encoder chosen. Nothing encodes it on the CPU:
where no GPU encodes, the share ends with "Screen sharing needs hardware
video encoding, which isn't available on this computer." The window
previews the same buffers, sent to it over the socket it hands the worker,
as a watched stream's are, or a small copy read back where it can't import
them; Discord's preview is the one picture read back, scaled down on the
GPU first, every five minutes. It offers Discord each codec an encoder
there encodes: AV1, H265 and H264 through Vulkan Video where the driver
encodes them, H264 through VA-API; and resends the newest picture when a
viewer asks for a keyframe or the screen has been still for a second, since
PipeWire sends nothing while a screen doesn't change. A switch opens the
dialog again on a thread of its own while the first screen goes on.
libwebrtc's own capturers aren't asked on Linux.

A camera can be shared too, such as OBS's virtual camera (v4l2loopback on
Linux, its DirectShow filter on Windows). The share menu lists the cameras
[the call's camera](voice.md#camera-video) lists, under CAMERAS, after the
screens and windows; on Wayland, where the portal picks a screen or window, a
"Screen or window" choice comes first. The menu stays available while live
so audio can be changed without opening the portal again. The worker films
the camera at the stream's resolution and frame rate rather than the call
camera's 720p at 30. On Linux its PipeWire stream takes the portal's place
in the GPU share (`gpu_share::Casting::camera`), and each picture is uploaded
once to the GPU that encodes it ([Cameras on
Linux](../client/video.md#cameras-on-linux)); elsewhere, and for the test
pattern, the worker films through the camera's own capture
(`camera::Camera::open_at`) and copies each picture into one buffer it keeps
for the next before the encoder takes it. Either way the worker reports the
camera's name as the stream's title, which its tile shows. Switching between
a camera and a screen works as between two screens.
`ICEBREAK_CAMERA_TEST_PATTERN=1` lists a test pattern camera to share.

Once Discord has started the stream, Icebreak unpauses it with op 22, as
Discord-video-stream does, and the worker gets its server and sends the video
there (`icebreak_discord_voice_net::stream_connection`). The connection is a call's
(`voice_connection.rs`), on voice gateway version 8 as Discord's clients use:
heartbeats acknowledge the last sequence number, and binary DAVE messages start
with one. It identifies with the stream's RTC server and `video: true`,
discovers its address, then uses `aead_aes256_gcm_rtpsize` transport
encryption. Icebreak offers H264, and AV1 then H265 before it where the GPU
encodes them ([Encoding on the GPU](#encoding-on-the-gpu)), and announces its
size with op 12, again whenever someone connects. Off Linux, H264 frames come from x264 (`vendor/x264-src`,
built from source) through FFmpeg on Windows x64 and through `native/h264.c`
on other platforms where no GPU encodes, with a keyframe at least every 30 s
and whenever RTCP asks for one, at most one a half second: every viewer who
lost the same packet asks at once, and a keyframe is many times a frame, so a
run of them at a rate that just dropped would be lost in its turn; [Choosing the H264
encoder](#choosing-the-h264-encoder) says how it's set up and why. Icebreak also
has VP8 (`native/vp8.c`, still built and tested); every Go Live sender known to
work sends H264. Each encoded frame owns the buffer it was encoded into
(`icebreak_discord_voice_net::pool`): the encoder takes one of three and the frame gives
it back when it's dropped, so its bytes reach DAVE without another copy. The
encoder says how big the unit it produced is before it is copied, and the
buffer grows to hold it, so a picture is never encoded a second time and its
unit is copied once, straight out of the encoder's own memory: x264's output or
FFmpeg's packet. Only a frame that came out of FFmpeg as several packets is
gathered first, into a buffer one frame big, and libvpx's frame always is. The
buffers start at 512 KiB, or at a frame's own cap where that is smaller, and
double as a frame needs, up to 2 bytes a pixel and 4 KiB more; three of those
are 1.5 MiB at rest, where one buffer of the cap took 4 MiB at 1080p before. A
frame beyond the three allocates its buffer rather than waiting for one. H264
goes as whole NAL units or FU-A fragments, H265 as whole
units or FU fragments (RFC 7798), and AV1 in AOM's [RTP payload
format](https://aomediacodec.github.io/av1-rtp-spec/v1.0.0.html), as
libwebrtc's packetizer sends it: OBU elements without their size fields,
temporal delimiters, tile lists and padding dropped, an element too large
for a packet carried on in the next, OBUs of different layers in packets of
their own, and a keyframe's first packet marked as starting a coded video
sequence (N). A frame with a malformed OBU isn't sent. DAVE leaves an AV1
frame's last OBU without its size, its trailer after it, and receivers keep
it so, since DAVE's decryptor reads the frame as it was sealed. Past a
frame's first 8 packets, the rest are paced at 2.5 times the stream's
target bitrate, as libwebrtc's pacer sends, or faster when that wouldn't
send the frame within two frames' time, up to 100 Mbit/s, so a keyframe
doesn't hold back the frames after it: a 1080p keyframe of 200 packets sent
at once can overflow buffers on the way, and fills the sender's uplink. A
frame's packets wait in a queue with when each is due, and go out from a
branch of their own, so the stream's sound, NACKs and receiver reports are
handled while a frame goes out, and a report is timed when it comes; the
next frame is taken once the queue is empty.

Four encoded frames wait for their turn at most. While they do, the stream
isn't taking frames as fast as they're made, and the worker skips the next
picture before encoding it, counting it (the Stream tab's "Frames skipped
(backed up)" row). Nothing a
viewer gets is missing from it then, so no keyframe is made: one is bigger
than the frames around it, and would back the queue up further. On Linux,
where a still screen sends no new pictures, the newest one is encoded once
there's room.

On Windows the worker holds `audio_io::FullSpeed` while it runs, as a call
does ([voice](voice.md)), so the pacing's 1 ms sleeps take 1 ms rather than
15.6.

Icebreak keeps the last 4096 video packets, about 1.1 s of a 35 Mbit/s
stream, none older than two seconds, and
when a viewer reports some lost with a generic NACK (RTCP 205), resends up to
128 of them as Discord's client does: on the RTX SSRC with RTX's payload type
and numbering, the original sequence number before the payload (RFC 4588), and
the repaired stream id (extension 12) in place of the stream id. A packet two
viewers lost is named in two blocks of the same report, and resent once. The
resends wait their turn (`rtp::Resends`) and go out eight at once, then a batch
a turn of the loop at 2.5 times the target: a NACK names up to 128 packets
because a burst just left a queue full, and answering it as one burst fills it
again. A request repeated while its answer is still on its way, half the
lowest round trip and no more than 100 ms (no longer than a viewer waits to ask
again), is the same lost packet, not another, and isn't answered twice. As
libwebrtc's retransmission rate limiter keeps them, the resends of the last
half second don't pass the target's rate: one that would isn't sent, and a
viewer still missing it asks again. And as libwebrtc's FEC controller gives its
encoder the estimate less the share NACK resends took, the encoder gets the
target less the share of what went out over the last half second that was
resent, half of it at most, set with each frame. The
camera in a call still resends at once. For 10 s after a viewer last asked
for a packet again, frames and resends go out at 1.25 times the target
rather than 2.5: no receiver report counts a packet a resend repairs as lost,
so this is how the pacer hears that a burst was too much for the path. A
frame still goes out within two frames' time where 100 Mbit/s does that. An RTCP sender report goes out every
second.

The share button's menu picks a resolution and a frame rate before sharing.
While live, Stream Quality changes both on the existing stream. The worker
keeps the capture and its audio, and reopens the encoder at the new format
when needed. The stream connection announces the new size, frame rate and
bitrate cap with its next frame in that format.

The quality presets are 720p, 1080p, 1440p or the screen's own size
(Source, up to 4K), at 5, 15, 30 or 60 fps, or any rate typed. It adds 480p, which Discord's
client keeps for its mobile performance preset. A plugin's `voice.go_live` takes any
frame rate too. A new picture goes out as often as the screen draws one, up
to the rate asked; the worker looks for one at most 1000 times a second. A resolution
of more lines than the screen picked has is disabled, as scaling never enlarges, and a remembered one that is
shares at Source for that stream. Its "Higher quality" checkbox, which
Discord's client doesn't have, has x264 work harder on each frame. The menu
shows it only where x264 is chosen: off Linux, with "Encode streams with the
GPU" off. The GPU's encoders have one setting, and x264 standing in where the
GPU has no encoder runs without it. Icebreak remembers the choice beside the
chosen audio devices (`devices.toml`), and starts at 1080p30 with it off.
The menu lists every screen, window and camera, and is never taller than
the window: where they don't all fit, as with many windows open or the window
short or zoomed, they scroll above the settings and Go Live, which stay in
view. Each setting is one row naming what's chosen, whose choices open beside
it: Audio, then Resolution and Frame rate in the order of the settings menu of
Discord's Go Live dialog (`id:"resolution"`, `id:"frame-rate"`), then Bitrate,
which Discord's client doesn't have.
A preset limits the picture's shorter side (`Resolution::fit`), so a 3440 × 1440
or an upright 1440 × 2560 screen goes out whole at 1440p. The longer side
keeps to 3840, and larger screens are scaled down to fit.

Bitrate is the most the stream may take, in bits per pixel a frame: Lean
0.03, Balanced 0.07 (unless chosen otherwise) or Sharp 0.12, times the
stream's pixels and frame rate, at most 35 Mbit/s. Balanced and Sharp take no
less than Discord's client does, 3.5 Mbit/s up to 720p and 9 above, and Lean no
less than 3.5. Balanced is 9 Mbit/s at 1080p, 15.5 at 1440p60 and 34.8 at 4K60;
Sharp is 14.9 at 1080p60 and reaches 35 at 4K60. It's chosen before going
live and kept for the stream, remembered in `devices.toml`; the cap follows a
change of resolution or frame rate. Op 12 announces it as `max_bitrate`, with
the frame rate as `max_framerate`. Discord documents no maximum for it
(docs.discord.food, Voice Connections, Stream Structure). Its own client
allows accounts without Nitro 720p30, and trials 1080p30 at 3.5 or 5 Mbit/s
for them. The camera in a call keeps to the client's 3.5 Mbit/s up to 720p
and 9 above.
Off the graphics card's path
([on Windows](#sharing-on-the-graphics-card-on-windows)), the worker converts
captured frames to I420 with libyuv, scales them with libyuv's filtering
scaler, and encodes those; the preview is the same
picture scaled down to the size the
window draws it, up to the stream's own size, at its frame rate. The worker
starts with the preview paused (`Frames::set_preview_paused`), and the window
un-pauses it only while it shows: while its view draws the stream's picture,
in its tile or in the corner (`CallVideoUi::own_drawn`), Rune reports that
picture on screen (`on_visible`, `own_visible`), the window has the
focus, and no page covers it (Settings, a server's or a channel's settings, or
a video in full screen, which draw over the call and leave its tile drawn);
or while it's popped out. It pauses it again as soon as the picture
leaves the view or a page covers the window, and while the window isn't focused, as Discord's client does
by default (`pauseSelfStreamPreviewWhenUnfocused`). Once a frame has waited
untaken for a quarter of a second the worker also makes no more until it's
taken. A window that draws on the GPU takes the share's own buffers, as it
does a watched stream's (`take_stream`), at the stream's full rate. Paused, the tile keeps its last
picture under Discord's "Your stream is still running!" and "We’ve paused
this preview to save your resources." Discord's thumbnails go on being made.

Under the cap, the bitrate follows what the sender's uplink carries
(`icebreak_discord_voice_net::congestion`). Sending more than it carries fills its
router's queue, and everything else the sender does online waits in it: a
game's ping climbs to hundreds of milliseconds and stays there while the
stream lasts. Discord's client runs libwebrtc's delay-based control on
transport-wide feedback (RTCP 205/15, about the sequence numbers of
extension 5), which Discord's stream server sends a sender on its UDP
connection too, about 9 a second. Icebreak doesn't read that feedback yet; it
measures the round trip from the receiver reports the server sends about the
video, about two a second, which echo the last sender report (`lsr`) with
the delay since (`dlsr`), as RFC 3550 describes, and reads the share of
packets lost from them. A queue at the router lengthens the round trip as
much as the delay it adds.

A stream starts at 2.5 Mbit/s, or its cap when that's lower. Each report
whose round trip is within 25 ms of the lowest of the last minute, with at
most 2% of packets lost, raises the target by 8%, up to the cap: about 17 s
from the start to 9 Mbit/s and 35 s to 35, with a report a second. It doesn't rise
past 1.5 times what went out over the last half second, video and resends,
counted in slices of 50 ms, nor before the stream has sent for that long: a
calm picture sends less than the target, and a target raised over it would
be tried on the uplink only once the picture gets busy, all at once. A
round trip more than 60 ms over the lowest in two reports in a row, not one
alone as after a keyframe, or more than 10% of packets lost in one, lowers
it to 85% of what Discord's server received, or of the target when that's
lower, and it doesn't rise again for 3 s. Packets lost in a report whose round
trip is still within 25 ms of the lowest are a burst that ran over a buffer
on the way, not an uplink that's full, and what arrived of it says little about
what the path carries: those cut the target by half the share lost instead, as
libwebrtc's loss-based control does, again with each report that still says so,
and the rate before the cut counts as the one it backed off from. What the server received comes
from its receiver reports at least 0.4 s apart: how far the highest
sequence number it got went, less the packets it counted lost meanwhile, at
the size of the packets sent lately. The server passes on viewers' reports
about the same video too, counted from further back than its own, so each
reporting SSRC (up to four, forgotten after 5 s of silence) keeps its own
count, round trips and queue reports: the rate received is the fastest of
their counts, a report that hasn't moved past the one it would be measured
from says nothing, and a viewer's longer round trip is compared with that
viewer's own lowest, not the server's. While a queue builds that's what the
uplink carries, however much more went out, so when a calm picture turns
busy at once and sends far past it, one back-off takes the target under
it. Without a count, as before the second report, it backs off from what
went out over the last half second. From
80% of the rate it backed off from, each rise adds a hundredth of that rate,
so it comes back to where the queue built slowly and stays there longer
before the next back-off; past 115% of it the uplink carries more than it
did, and the target rises by 8% again. It stays under the server's bandwidth
estimate (REMB) when that's lower than the cap, while the estimate is less
than 5 s old (one that stops coming no longer holds it down), and never goes
below 500 kbit/s. Without a measured round trip, as when reports don't echo a
sender report, the target doesn't rise from where it started. The encoder
follows a fall once the target is a tenth under its bitrate, and a rise once
it's a quarter over it, or a tenth where the target reached the cap, so a
target that wanders doesn't keep changing the rate control.

Discord shows a still of each stream, in the call and to people outside it.
Like Discord's client, Icebreak makes one once the stream connects and the
picture isn't black any more (a screen is black until what's shared draws),
then every 5 minutes: the picture scaled down to fit 512 by 288, a JPEG at
quality 92, or lower for a picture so busy that it would pass the 200 kB
Discord takes. The worker reports it as a data URI, and Icebreak uploads it with
`POST /streams/{stream key}/preview`. A failed upload is tried again a minute
later, up to three times; a newer still replaces an upload not done yet, and
stopping the share cancels it.

The share menu's Audio choices apply before Go Live and immediately
while sharing, independently of the video source: No audio, All applications,
or one application. Linux lists playback streams from the sound server when
the menu opens, independently of the screen or window picker. It groups them
by application name and program, excluding the call just as All applications
does. Selecting a group shares its current and new streams. The choice is
saved by name and program. When no matching stream is playing, the menu shows
Unavailable application and the stream sends no sound.

Windows selects an application by window title. It captures
the window's owning process and its child processes using WASAPI's include
process-tree mode. This shares an application's audio, not an individual browser
tab or one window within the same process. A closed or unsupported window gives
an audio error and keeps the video running without falling back to all applications.
Choosing No audio stops and releases capture; choosing another source opens a
fresh capture on the same stream connection.

Icebreak remembers the choice with the stream's quality (`devices.toml`, its
`audio`), as Discord's client keeps its Share Audio switch with the resolution
and frame rate (`soundshareEnabled` in its `ApplicationStreamingSettingsStore`).
On Windows a window's id ends with its window, so an application is remembered by its
program's file name, such as `game.exe` (`audio_io::window_programs`, kept in
`voice::State::stream_app`). When the share menu lists the windows, before
going live, a window of that program becomes the choice. While the application
isn't running, as it may not be after a restart, All applications is shared
and shown as the choice, and the application stays remembered until another
choice is made. A window chosen in this run that has closed, with no other
window of its program open, shows as Unavailable application. A live stream's
audio changes only when it's chosen.

By default a shared screen carries the sound every other application plays, as Discord's
client and Vesktop share it; Icebreak's own sound stays out, so viewers never hear
the call echoed back (`stream_audio`, with `audio_io::others` hearing the
applications). On Windows that means Icebreak's own process tree: another
Discord client's call is shared, since only its own processes can be left out
there. On Linux, PulseAudio or PipeWire's
PulseAudio server monitors each application's playback stream on its own
(`pa_stream_set_monitor_stream`, as pavucontrol's level meters do), and
streams from Icebreak's processes are skipped by process id. So are other Discord
clients' (Discord, Vesktop, Equibop, WebCord, Legcord, ArmCord, by application
name or program): with one of them in the call too, its sound echoed the call
back to the people in it. A sample a driver hands over that isn't a number
becomes silence, and a sum over 0.9 of full scale bends towards full scale
rather than clipping. The worker mixes them every 20 ms, waiting until an
application has 40 ms queued and keeping the newest 200 ms of each, and
encodes Opus at 64 kbit/s, what Discord's client gives a stream's sound. Frames go out
as plain Opus RTP on the stream's audio SSRC, DAVE-encrypted, with sender
reports, and op 5 marks them as shared sound (speaking flag 2). The Stream
tab gives the longest any application's sound waits to be mixed now and the
sound dropped since capture started, over the 200 ms or because the
connection couldn't take it. Nothing is
sent while no application plays. On Windows, WASAPI's process loopback hears
everything but Icebreak's own process tree as one stream, from Windows 10's 2004
update on; it can't leave other Discord clients out. Other systems share
video only for now, and so does the test pattern. The ignored Linux capture tests use a private PulseAudio server
and a quiet tone. They check that another process is heard, Icebreak's own
sound is excluded, and stopping a chosen player leaves the other one out.

On Windows, the opt-in `captures_and_encodes_selected_application_audio_on_windows`
test plays two quiet tones in separate processes and checks all-app capture,
isolation of each selected application, reopening capture, and an Opus round
trip. Run it with working speakers in a desktop session:

```sh
cargo test -p icebreak-audio --features discord captures_and_encodes_selected_application_audio_on_windows -- --ignored --nocapture --test-threads=1
```

This checks the local Windows capture and codec path, not delivery through Discord.

Each video packet carries the one-byte extensions a Discord client sends: a
transport-wide sequence number (id 5), playout delay (6), screen content
type (7) and the stream id `100` (11). The stream id is what ties a packet to
the stream op 12 declared. These ids aren't the ones in Discord's WebRTC
SDP, where 5 is playout delay: with only playout delay as id 5, Discord's
server drops every packet, and viewers time out with error 2012.

DAVE follows songbird's handshake (`dave.rs`) and encrypts each frame once the
group is ready. When the last viewer leaves, Discord makes the group anew, with
no key until someone joins; frames are held till then, never sent in the clear.
A stream's MLS group isn't the voice channel's: its id is the
RTC server id minus one, which Discord-video-stream found too. If the server's
proposals or commits name another group, Icebreak moves to it. The vendored
davey's `set_channel_id` keeps the key package already sent, so the streamer's
welcome still opens. Icebreak accepts the people op 11 names into the group, and
also those named in video attributes (op 12) or in the stream key.

Discord starts the group once someone watches: with nobody there, there's no
one to share a key with, and frames reach Discord's server with the transport's
encryption only. The log's `sending stream frames` gives both, `end_to_end` and
`watched`, and comes again when either changes.

Only debug logging builds the RTCP descriptions. NACK summaries count every
requested packet and list up to twelve sequence numbers.

With `ICEBREAK_LOG=debug`, Icebreak logs every 5 s while sharing what it sent and the
RTCP that came back (`stream sent`): receiver reports with the highest
sequence number Discord's server got and its echo of our sender reports
(`lsr`), its bitrate estimate (REMB), and keyframe requests, with the last
round trip measured (`round_trip_ms`), the target (`target_kbps`) and what
went out over the last half second (`sending_kbps`) and what the server
received (`received_kbps`). Each
change of the target is logged as "changing the stream's bitrate", with
`kbps`, the `reason`, the report's `round_trip_ms` and `lost` (out of 256),
and the lowest round trip (`lowest_ms`); the encoder following it logs "the
encoder follows the stream's target". The voice connection logs the voice server's RTCP too, to compare
with a sender Discord accepts. Messages the stream server sends are logged
too, except those carrying keys.

On Windows, when a Go Live UDP send returns WSAENOBUFS (10055), the
stream continues and counts the rejected packet in `send_buffer_drops`
in the same log. Viewers can still request missing video packets or a
keyframe through RTCP.

Watching works the same way in reverse. Clicking someone's LIVE badge, or their
tile in the call, sends op 20 and starts a worker with a watch job, one for
each stream. The worker
connects as a viewer, offers the codecs it decodes, and asks for video with
op 15. On Linux these are the AV1, H265, H264 and VP9 of the GPU the window
draws on, decoded in hardware; a worker with none, or whose window draws on
the CPU, offers no video and plays only the sound, and the tile says why
([video on the GPU](../client/video.md)). A 10-bit, PQ or HLG stream in
those decodes the same way and is [tone mapped to
SDR](../client/video.md#hdr-and-10-bit-streams); one of a kind the GPU
doesn't decode, such as 10-bit H264, plays only its sound and the tile says
so. On Windows x86-64 it offers what the window's GPU decodes of AV1, H265
and H264, then VP8, decoded on the CPU ([watching on
Windows](../client/video.md#watching-a-stream-on-windows)). Elsewhere it
offers AV1, H265, H264 and VP8, decoded on the CPU (H265 only where it's
built with its assembly; an iOS build offers VP8 alone). It
learns the streamer's SSRCs and codec from op 12 and op 14, taking the RTX
SSRC from the entry in `streams` that matches the advertised video SSRC.
The first media packet starts the sequence. Padding can't start it, and
retransmissions only count within the range already seen. Until the first
whole frame, if two consecutive media packets precede that start, the
viewer starts again from the pair. This keeps a stray first packet from
making the rest of the stream look late. The viewer puts RTP packets back
in order (`rtp::Reorder`) and together into frames
(`rtp::Assembler`: VP8 descriptors, VP9's (RFC 9628, keeping the lowest
spatial layer), H264 single units, STAP-A and FU-A, and
H265 single units, aggregation and fragmentation units, as Annex B; AV1's
OBU elements as OBUs, the last without its size, as DAVE's decryptor needs
it and dav1d takes it). As
libwebrtc's `NackRequester` in Discord's native clients does, it asks for a
missing packet at once with a generic NACK, then again every 100 ms (its
default round trip, a viewer's own being unknown) up to ten times, and takes
the resend from the streamer's RTX SSRC (RFC 4588); padding there, which
probes the path, is dropped. Packets after a gap wait for it at most 1.1 s,
the last ask and a round trip for its answer, and at most 4096 of them, about
that long at 35 Mbit/s and twice what libwebrtc's packet buffer holds. A
frame still missing a packet is dropped,
and so is everything after it until the next keyframe. So are frames while
none has come yet, and after one the decoder was too far behind to take: up
to 144 whole frames wait for the decoder, since a repaired gap hands on every
frame held behind it at once (66 at 60 fps).
It sends transport-wide congestion control feedback (RTCP 205/15,
`rtp::Arrivals`) about every packet that carries a transport-wide sequence
number (extension 5), as libwebrtc's receivers in Discord's native clients
send it when that extension and `transport-cc` are in use (docs.discord.food
lists `transport-cc` and `goog-remb` in the feedback of the video sections of
Discord's WebRTC answers, and extension 5 as transport-wide congestion
control): every 100 ms, from the first packet not yet reported to the newest,
each received with its arrival in quarter-millisecond steps or not, about the SSRC of the last
numbered packet. A packet that arrives after a feedback called it lost moves
the start back, so the next one reports it, as libwebrtc's periodic feedback
does. Discord's server sends a streamer this feedback about its uplink, so it
runs a transport-wide estimate on that leg; whether it runs one on each
viewer's leg isn't known, and where it does, a viewer without feedback leaves
it only receiver reports to measure a slow or throttled downlink by. `rtp::tests` reads a feedback packet libwebrtc's
`rtcp::TransportFeedback` built.
`stream_connection::loss_tests` streams through a fake server that drops
packets in bursts and delays them, and checks the frames the viewer gets. The
fake numbers its own leg to the viewer, reads the viewer's feedback, and on a
policed path sends the streamer its estimate as a REMB: down to 85% of what
the viewer received when more than 10% is lost or the one-way delay climbs
60 ms over its lowest, and otherwise up 8% a second. Through a policer at 1 and
2 Mbit/s the stream comes under it and the viewer gets a picture. The connection asks for a keyframe with a picture loss
indication, at most every 500 ms. It asks on joining and keeps asking at
that interval until the worker shows its first picture, even when the
decoder accepts frames without producing a picture. It sends a receiver report every second
(packets lost, the highest received, and the streamer's last sender report
echoed). A packet that comes after the frames went on without it, or a second
time, is counted received once (the 4096 sequence numbers below the highest
are remembered), so reordering isn't reported as loss the streamer would back
off for. With `ICEBREAK_LOG=debug` it logs what it received every 5 s (`stream
received`): packets out of order, resent, recovered, given up on, keyframes
asked for, the packets that carried a transport-wide sequence number
(`numbered`), the feedback sent about them, and the header extension ids that
came (`extensions`, as bits). Every voice and stream connection logs at
connect, at the default level, the experiments the server's ready message
offered and the bandwidth estimation experiment its session description
picked, if any. On Linux, the GPU the window draws on decodes the codecs it
has and the window draws its pictures as they are
([video on the GPU](../client/video.md)), and on Windows x86-64 the GPU
decodes AV1, H265 and H264 through Direct3D 11. What the CPU decodes (VP8
there; every codec on other systems) it does with libvpx or with the FFmpeg H264 decoder in
libwebrtc's archive (`native/decode.c`), AV1 with the dav1d in the same
archive (`native/av1.c`), a picture out for each frame in, or H265 with the
HEVC decoder of `vendor/ffmpeg-src`'s FFmpeg (`native/hevc.c`), which
libwebrtc's lacks, and writes RGBA at up to 1080p into the shared frames,
scaled first to the size the window draws the stream at, which the window
writes into the frames file's header (`Frames::want`): the picture is scaled
before it's made RGBA, which costs less than the window scaling RGBA each
time it draws. While the stream isn't on screen the worker still decodes each
frame, which the ones after it need, but doesn't make it a picture.
When a mobile sender signals its orientation in RTP, the viewer keeps the
last signaled orientation for that video source and applies it before display.
The upright dimensions determine how the picture fits in the shared frame.
dav1d takes 0.07 of a core for 1080p30 AV1 at 3.6 Mbit/s, against 0.1 for
H265 at the same bitrate. That FFmpeg is built with
its x86-64 assembly, without which H265 took over three times the processor
time. Watching is possible only in the call you're in, so clicking someone
sharing in another channel joins it first, once asked, and watches once the
call is connected; Discord drops a watch sent before. The stream's sound, Opus
on the streamer's audio SSRC, is DAVE-decrypted as audio and played by the
worker through `audio_io.rs` on the call's speakers (`stream_audio::Player`),
on a thread raised as a [call's are](voice.md). Being deafened silences it,
which Icebreak tells the worker with a `hear` control. Icebreak's workers
play as "Icebreak", which sharing leaves out, so a stream you watch never
reaches one you share. Watching a stream from Discord's own client works: H264
with DAVE. Discord's client shows Icebreak's stream at 1080p with its sound,
without the call's.

A playout (`stream_audio/player/playout.rs`) puts the sound's frames in
sequence order and plays 20 ms a turn into a short queue at the speakers. Both
waits start low and follow the link and the machine:

- The playout starts once 40 ms waits, or 100 ms after a lone frame. More than
  80 ms waiting as it starts piled up while the speakers opened or while sound
  had stopped, and all but the newest 40 ms is dropped.
- A packet that isn't there is waited for as long as the speakers still hold
  sound, to 10 ms before they run out. Then, if nothing has come, 20 ms is made
  up with Opus's concealment and the playhead stays, as a call's playout does:
  the packet still plays when it comes, and everything after it has that much
  longer to. A packet with later ones waiting behind it is waited for 60 ms at
  most, then made up from the next packet's forward error correction or by
  concealment, and if it comes after that, one turn is stretched the same way.
  After 100 ms missing in a row silence plays until sound comes again.
- Once nothing has been stretched for 5 s and frames have kept coming more
  than 20 ms before they were needed for a whole second, one quiet frame goes
  unheard, or after 5 s more any frame, fading into the next over 5 ms. With
  four or more frames to spare one goes each second at once.
- The speakers are asked to keep 40 ms (`player/pacing.rs`). If they run dry,
  which is this thread or the sound server being late rather than the link,
  they keep 20 ms more, up to 100 ms, and after 30 s without that 20 ms less.
  The stream stays open and nothing queued is dropped: PulseAudio takes the
  new size on the live stream (`audio_io/pulse/playback.rs`), and on Windows
  and through cpal it's how much the player fills. A queue fills only with
  sound that's already there, so while they keep more, the playout leaves
  that much more ahead of them before it counts a frame as to spare.
- The playout holds at most 200 ms, so a stall or a sender running fast never
  turns into lasting delay, and what waited through a stall of 300 ms is
  dropped. A packet longer than 20 ms plays over as many turns as it takes.

With `ICEBREAK_LOG=debug` the worker logs every 5 s what the sound did (`stream
sound played`): the mean wait in the playout (`held_ms`) and at the speakers
(`queued_ms`), the queue asked for, the times the speakers ran dry, and the
frames made up, late and dropped. The ignored test `a_streams_sound_delay`
(`player/tests/device.rs`) measures the delay on a private sound server
against a recording of it.

A watched stream's sound leads and its picture follows. Each SSRC's RTCP sender
report says what its RTP clock read at a wall-clock (NTP) time, which puts the
90 kHz picture and the 48 kHz sound on one timeline
(`av_timing::StreamClocks`). After each 20 ms turn the player says which sample
will be heard when, counting what's still queued for the speakers. For each
picture the worker reads its skew against the sound audible then: positive is
the picture ahead. It's read as the picture comes, so what's seen is ahead by
less: by the time it takes to decode and show. One more than 80 ms behind is
decoded, which the ones after it need, but not shown when a newer one already
waits. The last one always shows, so a screen that then stands still is never
left at an older picture. No picture is held back for the sound. A run of late
pictures is skipped for at most a second: skipping is for a clump that came
through at once after a lost packet, and pictures still late after that are how
the stream arrives (a sender whose picture trails its sound, say), so they're
shown until one is in time again, rather than freezing the stream.
The skew is unknown, and nothing is skipped, while either SSRC
has sent no report in 5 s, while no sound has played for 250 ms (a silent
stream, being deafened, the volume at zero) or while the two clocks are over 10
s apart, as after one began again. Reports are kept by SSRC, so a new SSRC is
unknown until it reports. The first picture always shows. Icebreak's own stream
reports the timestamp of the frame it sent last as the time of the report, so
its picture reads as ahead by that frame's encoding and pacing time: the error
shows a late picture rather than skips one. With `ICEBREAK_LOG=debug` the
worker logs the skew and the pictures skipped (`the stream's picture against
its sound`), and the [call's Stream tab](../client/calls.md) shows the last
picture's skew and the pictures skipped. How this looks on a real stream,
and whether the lips match, hasn't been checked.

The fake server (`testing/fake_discord.ts`) checks what a stream sends, without
DAVE, and streams its recordings to viewers, with sender reports for their
picture and sound; its header lists the controls that add a viewer, change a
stream's codec or recording (such as a 10-bit HDR one) or make its picture
lag its sound.

## On Android

Go Live's menu has one source there, Screen or app: Android's own dialog
(`MediaProjection`) picks the whole screen or a single app, each time, and
closing it shares nothing. Change Stream opens it again while the first goes
on. `stream_worker/android_share.rs` runs the share, on the worker's thread,
and `ScreenShare.kt` with `android_screen.rs` is Android's side of it.

- The system draws what's shared on the surface of the phone's hardware
  encoder, scaled to the stream's size, so no picture passes through Icebreak:
  nothing is copied, and there's no preview, neither in this account's tile,
  which says Live, nor for Discord. An upright screen goes out upright. When
  it turns, the encoder opens anew at the other shape on the same connection.
- It offers H265 and H264 where the phone lists a hardware encoder for them,
  and shares nothing where it lists neither. The encoder leaves out the
  pictures a fast screen draws between the stream's own (from Android 10; before
  it, they all go).
- A still screen draws nothing. The encoder repeats the last picture for a
  second, which sharpens it, and for a viewer's keyframe after that Icebreak
  has Android draw the screen again.
- While the uplink is backed up the encoder drops what's drawn, so a viewer
  misses nothing it needs, and the newest picture is drawn once there's room.
- Other apps' sound, what they play as media or in games, is recorded with it
  from Android 10 on, if the microphone is allowed. Apps can refuse to be
  recorded, and Icebreak's own sound and calls aren't among it.
- The call's foreground service takes the screen's type while something is
  shared. Stopping from the status bar, or closing the one app shared, ends
  the stream.
- Below Android 14 the size follows the whole screen; from 14 on, that of what
  was picked.

iOS has no Go Live yet.

## Sharing on the graphics card on Windows

On Windows x64 with "Encode streams with the GPU" on, a shared screen or
window stays on the graphics card (`stream_worker::windows_share`). Cameras,
the test pattern, ARM64 and macOS go by the CPU's path above.

Windows Graphics Capture, through the `windows-capture` crate, hands each
picture over as a texture, copied on the card into one the share loop reads
when its next frame is due. It takes BGRA8, or 16-bit float (scRGB) from a
screen whose output is in HDR (`DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020`),
Auto HDR included. The pointer follows Settings; Windows 11's yellow border
is turned off where Windows allows it. Where Windows takes a shortest update
interval, it's half the frame's time.

Shaders (`shaders.hlsl`, constants from `curve.rs`) scale the picture to the
stream's size, averaging enough bilinear taps to cover every source pixel, up
to eight a side. An HDR picture is also tone mapped, along [the Linux share's
curve](../client/video.md#hdr-screens): the light is counted from the screen's
SDR white, what's brighter than 0.9 of it rolls off along a shoulder that
reaches white at the screen's peak (DXGI's `MaxLuminance`, or 1000 nits where
it says none), all three channels scaled together so the hue stays, and the
result is encoded in sRGB. So SDR white comes out at 249 of 255 on a screen
that peaks far above it. SDR white is `DISPLAYCONFIG_SDR_WHITE_LEVEL`, asked
of the monitor's target path, found by matching its GDI name against each
path's source. The screen is asked again every second: a moved SDR brightness
slider applies from the next frame, and HDR turned on or off, or a window
moved between an HDR and an SDR screen, starts the capture again in the other
format. The shaders then write BT.601 limited-range luma and chroma into the
two planes of an NV12 texture, which `native/hwenc_d3d11.c` hands to NVENC on
the same Direct3D 11 device, with no copy to the processor's memory. The
settings, rate control and offers of AV1, H265 and H264 are those of [Encoding
on the GPU](#encoding-on-the-gpu). What goes out, and when, is one step for
pictures on the card and in memory (`stream_worker::outgoing`): the codec
offers, the cap, the encoder following the sender's target, and pictures
skipped while the sender is backed up. The processor reads back only small
copies: the window's preview when it shows, and Discord's still every 5
minutes.

The share leaves this path for the CPU's (libwebrtc's capturer, then NVENC or
AMF from memory, or x264) and logs "sharing off the graphics card's path" with
why, when a step fails: Windows Graphics Capture doesn't start or gives a
screen no picture within 3 s, an HDR screen gives no SDR white, the shaders or
textures fail, the card goes away, or NVENC doesn't open on the capture's
device for H264 (AMD and Intel cards, or a laptop whose capture runs on the
integrated GPU) or fails while encoding it. A switch to a camera also goes to
the CPU's path, and the share stays on it. The Stream tab's "Left the
GPU's path" row says which step failed (capture, no picture, converting or
the encoder), with no error text. Its "Captured" row
says "on the GPU", and "HDR" for an HDR source, while this path runs, and its
"GPU" row names the card; the log
names the card captured on ("capturing on the graphics card", `adapter`).

The vendored FFmpeg has D3D11VA turned on for it (`vendor/ffmpeg-src/update.sh`).

## Choosing the H264 encoder

OpenH264, in libwebrtc's archive, doesn't suit Go Live: on anything that moves
it drops frames rather than lower their quality, and with frame skipping off
its rate control runs far past the target.

Off Linux, x264 encodes every frame within the bitrate; Linux builds have no
x264, and encode H264 on a GPU only. `native/h264.c` uses its superfast
preset, or faster with "Higher quality", tuned for zero latency (a frame out
for each frame in, no B-frames or lookahead, a slice for each of up to four
threads), in Main profile, which Discord's client sends (profile-level-id
`4d0033`). Superfast is the default because it costs little processor time;
faster takes about twice as much for about NVENC's quality. Adaptive
quantization is off: it was the one setting that helped both screens and games
against x264's defaults. The bitrate peaks at the target over half a second's
buffer; a second's buffer let a second reach twice the cap, and a two-frame
buffer starved keyframes. Capped CRF ran past Discord's cap.

## Encoding on the GPU

On Linux every share encodes on a GPU, through Vulkan Video or VA-API in
`icebreak-media-hw`, whatever the setting says, as above; what follows is
FFmpeg's encoders off Linux.

Through Vulkan Video, a share encodes at the driver's first quality level, the
one whose pictures are done soonest, tuned for low latency with the hint that
they're a desktop's, with no B-frames and a frame out for each frame in. The
bitrate is variable, capped at the target over a quarter of a second's buffer,
so a calm screen stays below the cap and a burst stays small
([video](../client/video.md#vulkan-video)).

With "Encode streams with the GPU" in Settings, Voice & Video, on unless turned off,
a stream's H264 goes to the graphics card's encoder where it has one:
`native/hwenc.c` opens FFmpeg's NVENC encoder, then on Windows its AMF one
(AMD), and x264 when none opens.
It's on by default because it takes almost no processor time and looks better
than x264 at low bitrates. Intel graphics encode with x264 on Windows so far.
The setting lives in `layout.toml` and reaches the worker with each
`Job::Share`; a camera off Linux stays on x264. When the GPU's H264 encoder fails
during a stream, x264 takes over from that frame with a keyframe. When a
stream that had a GPU encoder goes on with x264, the voice panel shows a
warning while it does; one on x264 from the start, as on Intel graphics on
Windows, shows none. The worker
logs which encoder each stream got ("encoding the stream", `engine` and
`codec`), and for each codec none opened for, why each GPU encoder failed
("no GPU encoder opened"). The call's Stream tab shows the encoder and the
codec Discord chose ([Voice](voice.md)).

Windows x64 builds FFmpeg from `vendor/ffmpeg-src` with hardware encoders,
libx264 and HEVC decoding. Every FFmpeg symbol is prefixed so it can't meet the
FFmpeg inside libwebrtc. NVIDIA's driver and AMD's AMF runtime load only
when an encoder opens: the binary starts without either, and needs
NVIDIA's driver 520 or newer for NVENC, and for AMF an AMD driver with AMF
1.5.2 or newer, from about May 2026 on; an older one fails to open, and x264
encodes.

On Linux, VA-API tries each render node (`/dev/dri/renderD128` on) with the
libva driver its kernel driver calls for: radeonsi for amdgpu, iHD for
Intel's. Naming it overrides `LIBVA_DRIVER_NAME`, which NixOS and others set
to `nvidia` for browsers, and which would otherwise load NVIDIA's decoding-only
driver for every GPU, AMD's and Intel's too. NVIDIA's nodes encode through
Vulkan Video. NixOS keeps libva itself off the library path, so the
Nix package's wrapper and the dev shell put it there (`runtimeLibraries` in
`nix/native.nix`); it's no build input, or webrtc-sys would build LiveKit's
own VA-API encoder into libwebrtc. The AppImage takes the system's libva,
and the Arch package lists it as optional.

The settings match x264's where they can: low-latency tuning (NVENC's p4
preset, `ll`; AMF's `lowlatency` usage and balanced preset), no B-frames, a
frame out for each frame in, Main profile, keyframes every 30 seconds and when
asked, and variable bitrate capped at the target over half a second, which
leaves a calm screen below the cap rather than padding it. NVENC and AMF
change their bitrate as they run, without the IDR frame FFmpeg would
insert, with a patch to FFmpeg for each (AMF's sets the target, peak and buffer
on the running encoder). That is the one setting a GPU's encoder has: NVENC's
slowest preset looked no better than p4.

Where the GPU's encoder encodes AV1 or H265, the stream offers them too,
first, AV1 before H265, as Discord's client orders them: each looks better
than the one after it at the same bitrate. When the stream starts, the
worker opens each to see that it opens, closes it, and then opens the first
again: an encoder FFmpeg has isn't enough, the GPU and its driver must
encode the codec. One GPU encoder is open at a time, here and when the
codec or the size changes, where the running one closes before the next
opens: NVIDIA's driver (595.104) keeps a thread that reads the process's
first encoding session every ten seconds, and goes on reading it once it's
closed while a later one is open, which ended the worker with a
segmentation fault some seconds after a switch. There
is no AV1 encoder on the processor, so with "Encode streams with the GPU"
off, the stream offers H264 alone. Discord picks the codec Icebreak offers
first that every viewer's client decodes (op 4's `video_codec`), and when
someone who can't decode it starts watching, switches the stream with op
14; Icebreak then opens the other encoder and starts it with a keyframe,
dropping frames still in the old codec. When AV1 or H265 fails mid-stream,
or doesn't open again for a new size or after a switch, Icebreak withdraws
it with its own op 14 `codecs`, marking it not to encode. The update can go
out even while no video frames are being produced. Icebreak keeps the initial
offer for the handshake, so an encoder failure during setup can be handled
with the same update. After H265 fails, H264 is the only remaining offer.
If Discord hasn't selected an available codec after five seconds, Icebreak
ends the share with an error instead of leaving the video frozen. Encoder
failures log the operation and the FFmpeg error.
When Discord selects H264, Icebreak tries the GPU's H264 encoder before
falling back to x264. Another Icebreak watching keeps the stream in
AV1 or H265. Which of Discord's own clients decode H265 and AV1 isn't
checked yet.

AV1 encodes on NVIDIA's RTX 40 series and newer (`av1_nvenc` off Linux),
on AMD's RX 7000 series and newer and the Radeon 700M graphics, through AMF
on Windows (`av1_amf`), and on Linux wherever the GPU's Vulkan driver
encodes it. GPUs before those have no AV1 encoder, so the stream offers H265 and H264. On an
RX 7900 XTX with AMD's driver 32.0.31041.1004 on Windows, `native/hwenc.c`,
built on its own with FFmpeg's Windows build, encoded with `av1_amf`,
`h264_amf` and `hevc_amf`, forced keyframes and a bitrate change included,
and dav1d decoded the AV1; a whole Icebreak hasn't run there yet. On Linux a
share the portal picks encodes AV1 through Vulkan Video on NVIDIA's RTX 40
series, which the fake Discord decodes (see above). The packetizer was
checked against libaom's AV1 of the test recording, which dav1d decodes to
the same pictures after the packets are put back together, and against
DAVE, which decrypts it.

AMD's RX 7000 series codes AV1 in blocks of 64 by 16 pixels, and the
picture's size rounds up: 320x180 came out as 320x192, and AMD gives
1920x1080 as 1920x1082. FFmpeg hands the crop on beside the stream, which
RTP can't carry, so viewers may see the extra rows at the bottom; sizes
such as 1280x720 fit the blocks. See AMD's [alignment
documentation](https://github.com/GPUOpen-LibrariesAndSDKs/AMF/wiki/AV1-Encoder#av1-specific-api)
and [the issue about it](https://github.com/GPUOpen-LibrariesAndSDKs/AMF/issues/423).
The Stream tab gives the size Icebreak encodes, before the rounding.

Wine has no AMF runtime, so there AMF fails to open and x264 encodes.
