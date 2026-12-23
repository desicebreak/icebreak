# Matrix calls on a pure-Rust WebRTC stack

Matrix calls (MatrixRTC over a LiveKit SFU) run on a pure-Rust engine:
`crates/icebreak-livekit` is LiveKit's client side in Rust alone, and
`icebreak-matrix`'s `matrix-rust-webrtc` feature, on by default, plugs it
into matrix-rust-rtc as a second `MediaTransport` beside the vendored
`matrix-rtc-livekit` one over libwebrtc (the `livekit` crate and LiveKit's
C++ WebRTC build). A build with `matrix-libwebrtc` (`cargo build --features
matrix-libwebrtc` for the app) puts calls back on libwebrtc while the engine
is proven; only that build compiles libwebrtc for calls. The default build,
without Matrix, compiles neither engine. This page
describes the engine, what it still lacks, and what removing libwebrtc
takes ([Removing libwebrtc](#removing-libwebrtc)).

## The stack: str0m

The engine uses [str0m](https://github.com/algesten/str0m) 0.26 for ICE,
DTLS-SRTP, RTP/RTCP and SCTP data channels. str0m is sans-I/O: it owns no
sockets or threads, and the engine drives it.

- It takes and gives **encoded frames**: `Writer::write` packetizes an Opus
  packet or an H264/H265/AV1/VP9 picture, and `MediaData` events hand back
  depacketized frames. A hardware encoder's bitstream goes straight in, and
  frame encryption (LiveKit's E2EE) works on the same bytes, between encoder
  and packetizer, with no insertable-streams hook needed.
- Its `rust-crypto` provider does DTLS and SRTP with RustCrypto (`dimpl`
  for DTLS 1.2, `aes-gcm`, `p256`). Its self-signed certificate comes from
  `rcgen` over aws-lc-rs, which rustls links in this workspace anyway.
- It is one crate with four small ones under it (`str0m-proto`, `is` for
  ICE, `dimpl`, `sctp-proto`).
- It has simulcast send and receive (RIDs), TWCC, send-side bandwidth
  estimation, NACK/RTX, PLI/FIR, and a public Dependency Descriptor parser
  for AV1 SVC.
- It has no TURN client and no adaptive jitter buffer: see Connectivity
  and Audio below.

webrtc-rs's sans-I/O `rtc` 0.21 was the alternative: it has a TURN client
and more interceptors (GCC, jitter buffer, FlexFEC), but writes RTP rather
than frames, and its cryptography is `ring` or aws-lc-rs only.

## Joining a room

`Room::connect(url, token, options)` connects LiveKit's Rust signal client
(`livekit-api` 0.5.3's `SignalClient`, pure Rust: tokio-tungstenite and
rustls) and opens two str0m peer connections, each on its own sockets and
task (`peer.rs`, `net.rs`):

- the **subscriber**, which the server offers as soon as the client joins
  (data channels first, then an m-line per subscribed track);
- the **publisher**, which the engine offers when something is published,
  with LiveKit's `_reliable` and `_lossy` data channels in its first offer.

The server's candidates arrive as trickles in the browser's JSON form; how
the peers reach it is under [Connectivity](#connectivity). A peer task feeds str0m one input at a time (a datagram, a command
from the room, or a timeout) and drains its output after each, as str0m
requires; the first input is a timeout, without which str0m's ICE agent has
no clock and an answering peer never starts its checks.

The room's task (`engine.rs`) reads the signal connection and both peers. It
keeps the participants from the join response and `ParticipantUpdate`s and
turns everything into `RoomEvent`s: participants joining and leaving, tracks
published and unpublished (a participant's before they join or leave),
subscribed, unsubscribed and muted, active speakers, connected and
disconnected. Every track is subscribed as it's published;
`Room::set_subscribed` unsubscribes one by sid, or subscribes it again,
with LiveKit's `UpdateSubscription`, and resuming reports the ones
unsubscribed back to the server. LiveKit names a track in its m-line's msid
(`PA_participant|TR_track TR_track`), and moves a new track onto an m-line an
old one left, which str0m doesn't report as new media, and str0m keeps the
m-line's first msid; so the subscriber reads each m-line's msid from every
offer it accepts and treats a changed msid as a new track and an m-line
that stopped sending as a removed one.

The publisher connects in about 50 ms on the local stack, the subscriber
about a second after it: the server's subscriber ICE is slower, as it was for
libwebrtc with two peer connections. LiveKit's single peer connection mode,
which the libwebrtc path uses, is not implemented here yet.

## Connectivity

Each peer gathers its own candidates (`net.rs`, `turn.rs`) and trickles each
as it comes; candidates gathered before the peer's first offer and answer
wait for them:

- **host**: a UDP socket on the interface the system routes to the signal
  server (`signal.rs`), preferring IPv4;
- **server-reflexive**: the address a STUN Binding to each server in the join
  response reports, from that socket;
- **relayed**: an allocation on each TURN server in the join response, over
  that socket for `turn:` URLs, or over TCP (`?transport=tcp`) or TLS
  (`turns:`) to the server for networks that block UDP (`turn_link.rs`).
  The relay beyond the server is UDP either way, so the candidate is too.
  On a stream, STUN messages and ChannelData go back to back, each read by
  the length in its header, ChannelData padded to four bytes. TLS checks
  the server's certificate against the URL's host with what the system
  trusts (rustls' platform verifier, as Discord's WebSockets do). webrtc-rs's
  sans-I/O `rtc-turn` speaks TURN beside str0m, which has no client: Send
  indications, then ChannelData once a channel is bound, with permissions
  asked for as ICE first checks a peer;
- **ICE over TCP**: an active TCP candidate (RFC 6544). When ICE checks one of
  the server's passive TCP candidates, the peer opens a connection to it and
  frames each packet with its length (RFC 4571). LiveKit's TCP mux files a
  connection under the server ufrag in its first frame's binding request
  and closes one that starts otherwise, so only a binding request opens a
  connection, and one for another ufrag (after an ICE restart) opens a new
  one; other packets go on the connection there is, or are dropped.

str0m pairs and picks among them; the peer routes each packet it sends by
its protocol and source address. `ConnectOptions::connectivity` turns kinds
off, and `ConnectOptions::ice_servers` adds STUN or TURN servers to those
LiveKit names.

## Resuming

When the signal connection closes, the server sends `Leave` with the
`Resume` action, or a peer's ICE stays disconnected for 3 s (ICE often
recovers by itself sooner, as when a pair fails while another is
nominated), the room resumes the session as LiveKit's clients do (`resume.rs`) and says so with
`RoomEvent::Reconnecting`, then `Reconnected`. One attempt:

1. reconnects the signal WebSocket with `reconnect=1` and the participant's
   sid, so the server keeps the participant, its tracks and subscriptions;
2. sends `SyncState`: the subscriber's last offer and answer, the published
   tracks, and no subscription exceptions;
3. restarts the publisher's ICE, if it has published: a new offer with new
   credentials and the same candidates. The server restarts the
   subscriber's ICE itself, with an offer the engine answers as any other.
   The engine has the publisher take the answer before any candidate the
   server trickles after it, which would otherwise go with the old
   credentials and leave ICE-TCP, where only this side connects, nothing to
   check;
4. waits up to 15 s for both peers' ICE, checks the signal connection is
   still up, and sends what the signal client queued meanwhile (mutes,
   new tracks).

Five attempts back off from 0 to 4.8 s; a peer connection that has stopped
for good ends them at once. The ICE servers in the reconnect response aren't
used; the peers keep those from joining.

## Rejoining

When resuming fails, the server asks for a full reconnect (`Leave` with
`Reconnect`), or str0m gives up on a peer connection, the room joins again
as a new participant, as LiveKit's clients escalate (`session.rs`):

1. it closes what's left of the old signal connection and publisher;
2. it joins with a new token, from `ConnectOptions::tokens` (the Matrix
   transport asks the authorisation service again) or else the one the
   server last refreshed, with new peer connections; four attempts back off
   from 0 to 6 s;
3. it ends every subscription with `TrackUnsubscribed`, says who left while
   it was away, and subscribes anew from the new subscriber offer;
4. it publishes every live track again, muted or not as it is now. Each
   `LocalAudioTrack` keeps its handle: frames go to the new publisher from
   then on (the track's sid changes), and frames sent while the room
   rejoins are dropped.

`RoomEvent::Reconnected` follows once the tracks are published. If joining
fails four times, or publishing again fails, or the server ends the session,
the room ends with `RoomEvent::Disconnected`.

## Audio

`Room::publish_audio` sends `AddTrack`, waits for `TrackPublished`, then
offers a send-only Opus m-line whose msid track id is the track's `cid`, which
is how the server matches the two. `LocalAudioTrack::capture` takes PCM in any
chunk size, encodes it in 20 ms packets, stamps RTP time in 48 kHz samples and
sets the RFC 6464 audio level LiveKit's speaker detection reads. It waits
while the peer's queue is full, so a capture loop runs at the network's pace.
Muting stops packets at once and tells the server, which tells everyone.

A stereo track (`publish_audio`'s `stereo`) is announced with LiveKit's
`TF_STEREO` audio feature and takes PCM in two channels, interleaved,
encoded at 64 kbps for any audio rather than 32 kbps for voice: below
that, Opus folds the channels together. str0m's codec parameters are the
whole peer's, so the publisher marks Opus's `a=fmtp` line in each stereo
track's m-line with `stereo=1;sprop-stereo=1` itself, in every offer. The
server then offers `sprop-stereo=1` to subscribers. A subscriber decodes in
two channels only if its answer asks for `stereo=1`: this engine decodes a
track in two channels when its `TrackInfo` carries `TF_STEREO`, but
libwebrtc's subscribers in two peer connection mode, Icebreak's default
engine and LiveKit's Rust SDK among them, don't ask, and hear it in mono.

A subscribed track plays out through the jitter buffer Discord's calls use
(`icebreak-opus`'s `Playout`; docs/discord/voice.md describes it): str0m
hands each packet over as it comes, in any order (`reordering_size_audio`
0), with its RTP sequence number and timestamp, and every 20 ms the track
plays the next frame, decoded, rebuilt from the next packet's FEC or
concealed, and skips a quiet frame now and then if the sender's clock runs
fast. A frame that doesn't decrypt plays as nothing, as DAVE's drops do.
The 20 ms clock runs only while packets wait or a speaker plays. Frames are
48 kHz, in two channels for a stereo track and one otherwise, shared as
`Arc<[i16]>` by the track's listeners, and nothing is decoded while no one
listens.

Sending goes through the `AudioCodecs` trait. The default, `Ropus`, is
`icebreak-opus`: the ropus wrapper Discord's calls use, so one Opus serves
both. Another encoder goes in through `ConnectOptions::audio_codecs`.

## Frame encryption

With `ConnectOptions::encryption` set to a `KeyRing`, audio is encrypted as
LiveKit's GCM frame cryptor does it, so libwebrtc and browser peers decrypt it:
the Opus TOC byte stays in the clear and is authenticated, the rest is
AES-128-GCM ciphertext and tag, followed by the 12-byte IV, the IV's length and
the key index. Keys are imported as material and derived with HKDF-SHA256
(salt `LKFrameEncryptionKey`), which is what MSC4195 asks of MatrixRTC's
per-participant keys. Publications are announced as GCM-encrypted, and only
tracks the server says are encrypted are decrypted.

A `KeyRing` holds keys per participant identity, up to 256 indices each, and
falls back to shared keys for rooms with one secret. `set_local_index`
switches the key our frames go out under. While the ring has no key for us,
frames are dropped, never sent in the clear; a frame that doesn't decrypt is
dropped too. RustCrypto's `aes-gcm`, `hkdf` and `sha2` do the cryptography.

Each encrypted track reports how its frames fare as
`RoomEvent::EncryptionState`, by participant identity, when that changes,
as libwebrtc's frame cryptor does: `MissingKey` when a frame names a key
index the ring has nothing at (our own included, while we have no key),
`DecryptionFailed` when the key there doesn't open it, `EncryptionFailed`
when our own doesn't seal, and `Ok` once frames go through again. A
remote audio track decrypts only while someone listens, so reports only
then. Neither side ratchets keys or asks for them: MSC4195's
per-participant keys never ratchet, and LiveKit's E2EE has no key request,
since MatrixRTC sends keys over to-device messages.

Sent video is encrypted in H264 only, as LiveKit's cryptor does it: in the
clear up to the first slice's NAL header and one byte more, the rest
ciphertext, tag, IV and trailer escaped as RBSP so no start code appears in
them. Receivers authenticate the clear part as their depacketizer gives it
back, so a frame first takes that form: four-byte start codes, the zeros
before them gone, access unit delimiters dropped, as libwebrtc's encoders
write it already. libwebrtc's depacketizer also rewrites an SPS whose VUI
has no bitstream restriction, adding one with no reordering and as many
pictures buffered as the stream refers to, so its decoder holds none back;
the GPUs' encoders write no such restriction, so the SPS is rewritten the
same way before the frame is encrypted (`e2ee/sps.rs`). x264's needs
nothing. Receivers read any IV from the frame, so the IV is
chosen to keep the frame readable: the IV and trailer must come out of
escaping unchanged, no start code may straddle the clear part's end, and
the first slice's first three header fields must read the same through the
ciphertext. That last is libwebrtc's: its depacketizer reads the slice's
`pic_parameter_set_id`, which in an x264 keyframe falls past the clear byte
(its `slice_type` 7 takes seven bits), and drops a keyframe whose PPS it
doesn't know. The first IV is libwebrtc's (stream, RTP time, count); the
next random ones, about two tries for a keyframe and one otherwise. AV1
isn't sent encrypted, since str0m's packetizer reads the OBU headers it
would hide, nor H265, which LiveKit's cryptor names no clear bytes for.

## Receiving video

The subscriber accepts H264, H265, AV1 and VP8. Icebreak only receives
VP8. The publisher leaves it out of its offer. For each media line, str0m
reassembles packets into complete frames. H264 and H265 use Annex B with
four-byte start codes, AV1 uses OBUs and VP8 starts at the frame tag.
A video track arrives in `RoomEvent::VideoSubscribed` with a `RemoteVideoTrack`, whose `frames()`
hands every listener the same `EncodedFrame`s (codec, keyframe flag, 90 kHz
RTP time, `Arc<[u8]>`) until the track is unsubscribed. A listener starts at
a keyframe: while no one listens, the track holds the latest keyframe and
up to 30 frames after it, which the next listener gets first; with none
held, `frames()` asks the sender for one. LiveKit sends its first keyframe
as soon as it subscribes the track, often before the program's decoder
listens, and asks the sender for the next only a second later. After a gap (lost
packets, a frame that didn't fit the track's queue or didn't depacketize, a
frame that didn't decrypt) the track drops frames until the next keyframe
and asks for one: PLI, or FIR where the m-line takes only that, at most
twice a second, through the subscriber's peer. A frame that doesn't
depacketize is dropped without failing the connection.

`RemoteVideoTrack::set_view` sends LiveKit's `UpdateTrackSettings`: a size,
which makes the server forward the simulcast layer nearest it, `(0, 0)` for
its best (asked as high quality, since without a size the server goes by
quality, low unless told, which a one-layer track doesn't have), or `None`
to pause the track. Encrypted frames are decrypted as
LiveKit's cryptor makes them: H264 keeps everything up to its first slice's
NAL header and one byte more in the clear, and RBSP-escapes the ciphertext,
which the receiver unescapes before decryption. AV1 encrypts the whole
frame. VP8 leaves the first ten bytes of a keyframe or three bytes of an
interframe clear. The receiver uses the depacketizer’s keyframe flag to
choose the length. Icebreak cannot decrypt H265 because LiveKit’s cryptor
doesn’t define its clear prefix.

## Sending video

`Room::publish_video` publishes a track of one to three layers, largest
first, in H264, H265 or AV1, and returns a `LocalVideoTrack` and the
`VideoRequests` its receivers make of the encoder. Layers are LiveKit's:
with simulcast, each a stream of its own under the rids `f`, `h` and `q`
(qualities high, medium and low, the smallest `q`), two layers being `h`
and `q` as LiveKit's clients make them; one layer is one stream without a
rid, announced as high quality, as the server expects. `AddTrack` carries
the layers' sizes and bitrates, and `simulcast_codecs` for more than one;
the offer's m-line sends one stream per rid (`a=simulcast`), with RTX.
`send(layer, frame, rtp_time)` takes each layer's encoded frame of a picture
at the same 90 kHz time; H264 goes under a negotiated payload type in
packetization mode 1, Main profile where offered, which Icebreak's
encoders make. It never waits: a frame the publisher's queue has no room
for is dropped, and the layer's next must be a keyframe. While muted,
frames are dropped; unmuting asks every layer for a keyframe.

What the encoder must do comes as `VideoRequest`s: `Keyframe { layer }`
for a PLI or FIR on the layer's stream, and `Bitrates` with each layer's
bitrate, or `None` to pause it, whenever which layers send, a bitrate
falls, or one rises by an eighth or more. A layer that starts again asks
for a keyframe, and so does the largest still sending when one pauses. A
`SubscribedQualityUpdate` that doesn't only take layers away asks every
watched layer for a keyframe: someone new may be watching, and LiveKit's
own request for one waits behind its last for that layer, up to a second;
it asked for one on every layer when the sender's connection came up,
just before the first viewer subscribes. A rejoin publishes the track
again and asks every layer for a keyframe.

The bitrates come from what anyone watches and what the link carries. The
publisher's peer runs str0m's bandwidth estimate, Google's congestion
control over transport-wide feedback, starting from 1 Mbit/s, and its
pacer, which sends at the estimate. The subscriber's peer only gives the
server its feedback. A layer written faster than the pacer sends, as one is
while the estimate still falls, queues what can't go, and a paused layer
keeps sending that queue, ahead of the smaller layers. So once a layer's
frames have waited over 250 ms in the pacer, the publisher drops its frames
until it has caught up, then asks its encoder for a keyframe
(`peer/backlog.rs`); for a second after, the layer's frames go however long
they wait, since a keyframe can take the pacer longer than that. The estimate is shared as libwebrtc's simulcast
allocator does (`local_video/bitrates.rs`):

1. 64 kbit/s is set aside for sound.
2. Each track's smallest layer that LiveKit's `SubscribedQualityUpdate`
   (dynacast) says anyone watches is held its least, a quarter of its
   ceiling: it always sends. A one-layer track is watched whenever any
   quality is.
3. Each track's watched layers, smallest first, are filled to their
   target, three quarters of their ceiling, as libwebrtc's are. A larger
   one sends only once those below it have their target and its own least
   fits, and is paused, with every larger one, as soon as it doesn't. A
   paused layer starts again only with a fifth more than its least to
   spare. The largest sending takes what's left up to its target.
4. Anything more tops the sending layers up to their ceilings, smallest
   first.

Screen shares go before cameras. When the estimate drops, the largest
layer stops at once, and so do the resends of what it sent, which str0m
would otherwise keep answering the server's NACKs with: LiveKit moves a
viewer to a smaller layer only once its stream tracker sees the larger one
stop (a 500 ms cycle without five packets) and a keyframe then comes on the
smaller one, which it asks for, and anything still arriving of the larger
layer holds the viewer on it. LiveKit ignores the deprecated
`UpdateVideoLayers`, so stopping the layer is the signal. The estimate is told what every watched
layer would send, so it probes for that. The estimate grows only with
what's sent, so while a layer is paused the publisher pads its media, as
str0m advises an SFU to, up to what would start that layer again (every
layer before it at its target), within the estimate.

What a layer sent before the estimate fell waits in the narrowed link's
own queue, not str0m's pacer, which holds a few frames, and reaches the
server after the layer paused. The smaller layers then about fill what the
link carries, so the keyframe LiveKit asks for waits behind that queue
too, and a drop-tail queue may lose part of it: LiveKit asks again after
twice the round trip, at most a second.

## Video: the interface to the hardware layer

`icebreak-matrix`'s `rust_webrtc::video` defines what the transport needs
from `icebreak-media`'s hardware encoders and decoders to publish:

- an `EncodedVideoSource` per publication: its codec and simulcast layers,
  encoded frames (`EncodedFrame`: Annex B or OBUs in an `Arc<[u8]>`, key frame
  flag, layer, capture time) sent to a channel the transport gives it, and
  two controls the transport drives: `request_keyframe` (PLI/FIR, a new
  subscriber) and `set_layer_bitrate` (the layer's share of the bandwidth
  estimate among what LiveKit's `SubscribedQualityUpdate` says anyone
  watches; `None` pauses it);
- `VideoDecoders`: which codecs this machine decodes in hardware, which the
  subscriber's SDP offers, and an `EncodedVideoSink` per subscribed track
  taking whole decrypted frames, answering `NeedKeyframe` when it lost its
  reference.

The program puts each source in a `VideoSources` the transport shares, by
the kind it publishes as. Its camera is one (`voice/rust_simulcast.rs`),
encoded on the camera's thread in H264, once per layer. On Linux a GPU
does it (`voice/rust_gpu_simulcast.rs`): the camera's picture, as
PipeWire films it, is uploaded once, and each layer is scaled from the
upload and encoded there, as `docs/client/video.md` describes under
Cameras on Linux; a computer with no GPU that encodes H264 says so when
the camera is turned on. Elsewhere (`voice/rust_cpu_simulcast.rs`) the
encoder Discord's camera uses off Linux does (`icebreak_media::encode`),
each smaller layer the one before halved by averaging every 2×2 block.
The layers are the picture's own size, within 1280×720, then each half
of the last while it's at least 180 rows, at most three, with LiveKit's
bitrate for each height: 1280×720, 640×360 and 320×180 for a 720p camera,
so the server picks a view's layer by its true size. A paused layer isn't
encoded, a frame the channel has no room for makes the layer's next a
keyframe, and nothing is encoded before the source is published.

## The MatrixRTC transport

With the `matrix-rust-webrtc` feature, `icebreak_matrix::rust_webrtc::
RustLiveKitTransport` implements matrix-rust-rtc's `MediaTransport`,
`TransportConnection`, `LocalTrackHandle` and `RemoteTrackHandle` over the
engine. It exchanges the Matrix OpenID token for an SFU token as the
libwebrtc transport does (MSC4195 `/get_token`, or the legacy `/sfu/get`),
keys connections by `livekit_service_url`, and maps memberships to the same
pseudonymous identities. It publishes microphone and screen-share audio,
and a camera or screen share from the source the program put in
`VideoSources` for it (`rust_webrtc/sending.rs`): a task moves the
source's frames into the engine's `LocalVideoTrack`, each at its capture
time on the 90 kHz clock, and its receivers' requests back to the
source, keyframes by layer and each layer's bitrate as
`set_layer_bitrate` (`None` to pause it). The program's camera source
aims each layer's encoder at that bitrate. What it receives from the
others goes into a `Remote` registry the program reads: received cameras and
screen shares, keyed by person and kind, rather than through
matrix-rtc-media's `video_frames`, which would hand over decoded pictures;
every published track, received or not; and who is in the SFU's room.
`apply_constraints` unsubscribes a stream turned off (`enabled: false`),
and again whenever the server subscribes it, until it's turned on; it turns
a video stream's demand into the track's view: a tile's size, 320×180 for
low, 640×360 for medium, the best layer for high, or paused when it isn't
visible.
`msc4195_key_handler` builds `matrix-rtc-media`'s `MediaKeyHandler` over a
`KeyRing`, so the keys `matrix-rtc-core` signals reach the engine; given the
same ring in its options, the transport encrypts as Element Call does.
`matrix-rtc-media` keeps one stream per person and kind, so when a person
publishes a track again (a microphone turning stereo, say) the transport
reports the old one removed before the new one added, and drops the old
one's removal when the server only sends it afterwards.

`RustBackend` hands this transport and key handler to the vendored `Call`
through its `media_backend` option, a small patch described in
vendor/matrix-rtc-livekit/README.icebreak.md. Unless the build asks for
libwebrtc (`matrix-libwebrtc`), `icebreak-matrix`'s voice worker sets it on
every join and runs the call in
`voice/rust_engine.rs` rather than through the LiveKit SDK's room: it
publishes the microphone, reads it with Icebreak's own audio streams
(`icebreak-audio`) and runs it through Discord's whole microphone chain, the
same code in the same order with the same settings
(`icebreak_audio::microphone`; see
[Discord's microphone](../discord/voice.md#microphone)): WebRTC's echo
cancellation and high-pass filter (sonora's port), the room's reverb out if
asked, the noise suppressor chosen in the voice settings (DeepFilterNet,
RNNoise or off), WebRTC's gain control, Icebreak's leveling and the
microphone's volume, then the voice gate or the push-to-talk keys. The
canceller's reference is the speakers' mix as written, silence included,
expected back 60 ms later, as in Discord's calls. The chain hands over 20 ms
at a time, and the track sends a frame of it every 20 ms: when the gate
opens, the 100 ms it kept from before goes first, and the voice that much
later until it shuts, as Discord's call queues it. While the gate is shut,
the keys hold it back or the track is muted, the track still takes a frame
every 20 ms, silence or dropped, so its RTP clock keeps time and listeners'
buffers see no jump when speech starts. With the stereo microphone setting
on, the microphone opens in two channels and goes raw, as Discord's does,
and the track is published as stereo Opus; when the setting changes, the
microphone opens again in the new channels and the track is published
again in them. The suppressor is kept when the microphone changes. The
speakers' thread mixes every remote microphone's frames, already in order
and concealed, a stereo voice averaged down to one channel, 20 ms at a
time, keeping at most 100 ms of each person waiting, each at the volume
chosen for that person: their voice's, and for a share's sound their
stream's, which starts at Discord's default for a stream.
A participant's tile warns, as on libwebrtc (`voice/rust_keys.rs`), when
their device isn't cross-signed or their identity changed since it was
verified, both checked again every 5 seconds; when their frames don't
decrypt with the key that came (at once, until they do); or when their
media key hasn't arrived, by their frames' word for 10 seconds or 10
seconds after they appeared; the first warning is the call's. The
transport passes the engine's verdicts on as `EncryptionStateChanged`.
Our own frames failing to encrypt mutes the microphone with an error
until they encrypt again. A refused key is an error, and a link the
engine is re-establishing shows the call reconnecting.
A member gets a tile while the SFU has them in its room, or for ten seconds
after their membership arrives while they connect: a client that crashed
keeps its membership for up to an hour, but the SFU lets it go within about
20 seconds, as it does one that left, and its tile goes then.
It attaches a remote microphone when the engine announces it or
when the roster shows one it missed. Mute, deafen, device choice, speaking
and the roster work as on libwebrtc. Each remote camera has its own decoder thread.
It starts at a keyframe and requests another after a gap or decoder error.
On Linux, `voice/rust_gpu_video.rs` uses `GpuWatch` on the GPU that draws
the window. `Feed::watched_on_gpu` passes the resulting DMA-BUFs to Rune
through `Frames`. If the GPU cannot decode the camera’s codec, or on other
platforms, `icebreak_media::decode` supplies RGBA pixels at the tile’s size.
Rune keeps either kind of picture in `participant_frames`.

A published screen share adds **Watch stream** to the participant’s tile.
The transport subscribes to the share and its audio only while watching
(`voice/rust_screens.rs`). **Stop watching** unsubscribes from both.

On Linux, screen shares use the same GPU path as cameras. If the GPU
cannot decode VP8, libvpx takes over starting with the first received
frame. For other unsupported codecs the tile reports that video is
unavailable (`Watching::undecodable`). Other platforms use software decoding
at the displayed size, up to 1920×1080. The viewer can open the stream
full screen or pop it out, and hears its sound alongside the speakers.

This account's camera (`voice/rust_filming.rs`) films into the self-view,
mirrored, and into the camera source. The camera track is published once
the camera's first picture has come, at that picture's size, and from then
on muted when the camera is turned off and unmuted when it's turned on
again, as the libwebrtc engine and Element do; the camera closes while
off. A camera whose first picture is another size than the track's, as
when another camera is chosen, needs other layers, which a track can't
change once negotiated, so the camera is published anew: the old track
is unpublished, and a new one with layers for the new size takes its
place. Until then, pictures of the new size go only to the self-view.
Sharing the screen (`voice/rust_sharing.rs`), on Linux, takes what the
portal's dialog picks through `icebreak-media`'s `call_share`: PipeWire
hands the screen's pictures over as DMA-BUFs, and Vulkan Video or VA-API
scales and encodes them to H264 on the GPU the window draws on where it
can, as Discord's share does, but on a thread of the program rather than in
a stream worker, since the transport sends the frames. The share is
published once its first picture comes, as one layer the size its pictures
are sent at, within the resolution chosen, with LiveKit's bitrate for a
screen that size and rate (5 Mbit/s for 1080p at 30 frames a second, 2 for
720p, 1 below, in proportion to the rate). Nothing is encoded for the call
while no one watches, and a still screen sends a frame a second. A window
resized to another size is published anew, as a camera is; switching what's
shared asks the dialog again and keeps the share. The window previews the
same DMA-BUFs, or a copy scaled and read back on the GPU where it doesn't
import them. Off Linux, and on libwebrtc, sharing the screen says it works
in Discord calls for now.

The LiveKit SDK's libwebrtc publisher, which Matrix calls run with
dynacast, announces a one-layer video track as low quality but takes its
encoding for high, and turns it off when the server asks for low only: a
screen share it publishes without simulcast reaches no one, on either
engine. The tests' publisher shares in simulcast layers.

## What is missing

- **Frame encryption** for received H265, and for sent AV1 and H265. Key
  ratcheting on decryption failure, which LiveKit's shared-key mode can use
  and MatrixRTC doesn't, isn't implemented.
- **Layer switches under a second on a link that narrows**: when the link
  drops below what's sent, pictures stop for about a second: the estimate
  takes a moment to fall, the bottleneck's queue drains, LiveKit's tracker
  sees the paused layer stop only at the end of its 500 ms cycle, and the
  smaller layer's keyframe comes through the same narrow link. About one
  time in four, LiveKit keeps the viewer on the paused layer, asking for
  its keyframes, for about four seconds more before it switches.
- **Connectivity**: host candidates on one interface; TURN over DTLS.
- **Single peer connection mode**, which saves the second ICE and DTLS
  handshake. The stack's server (livekit-server 1.10.1) serves it at
  `/rtc/v1`, but nothing specifies it beyond one-line comments in the
  protocol: the client offers in the join request's `WrappedJoinRequest`,
  with spare receive-only m-lines, the server always answers, asks for more
  m-lines with `MediaSectionsRequirement`, and names remote tracks in the
  answer's `mid_to_track_id`. When the server wants a new offer to fill a
  spare m-line is only in its Go source and the SDKs; LiveKit's Rust SDK
  finds new tracks by diffing libwebrtc's transceivers after each answer.
  It would make the engine's peers one, and change resuming, rejoining and
  ICE restarts with it. Joining is 90 to 125 ms to published on the local
  stack now, with both handshakes at once.
- **Stats**: only packets received per track.
- **A shared screen's sound**, and sharing the screen off Linux.
- **Calls on phones**: opening the microphone ended the app on Android, so
  Android and iOS list a voice channel as an ordinary room
  ([Android](../building.md#android)).
- **VA-API in the program's own process takes `LIBVA_DRIVER_NAME`'s
  driver for every GPU**, so where it names another GPU's than the
  window's, a watched share decodes on the CPU, and VA-API encodes nothing
  on the window's GPU for the camera or a share.
- **VP9** isn't received: the subscriber offers no VP9, though the GPU
  decoders take it. A publisher with VP9 as its only codec isn't shown.

## Tests

The live tests need the local stack (`scripts/test-stack up`), and the TURN
ones a TURN server that relays to loopback peers, over UDP, TCP and TLS.
LiveKit's own TURN server doesn't relay to the SFU inside the stack's
container, for libwebrtc either, so the tests use coturn in a container on
the host's network, with a certificate for `localhost` from a throwaway
authority that `SSL_CERT_FILE` names for the TLS test:

```sh
dir=$(mktemp -d) && cd "$dir"
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -keyout ca.key -out ca.crt \
  -subj /CN=icebreak-test-ca -addext basicConstraints=critical,CA:TRUE \
  -addext keyUsage=critical,keyCertSign
openssl req -newkey rsa:2048 -nodes -keyout server.key -out server.csr -subj /CN=localhost
printf 'subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\n' > ext
openssl x509 -req -in server.csr -CA ca.crt -CAkey ca.key -CAcreateserial \
  -days 2 -out server.crt -extfile ext && chmod 644 server.key
podman run -d --rm --name icebreak-test-coturn --network host -v "$dir:/certs:ro" \
  docker.io/coturn/coturn@sha256:a00afb5b4890de4df22bbe70379c6b316685dffee297d53cac1271dcb91fab93 \
  -n --listening-ip=127.0.0.1 --listening-port=3479 --tls-listening-port=5349 \
  --relay-ip=127.0.0.1 --allow-loopback-peers --lt-cred-mech \
  --user=icebreak:icebreak --realm=icebreak --cert=/certs/server.crt \
  --pkey=/certs/server.key --no-dtls --min-port=50200 --max-port=50250 --no-cli
export SSL_CERT_FILE="$dir/ca.crt"
# Afterwards: podman stop icebreak-test-coturn; rm -r "$dir"
```

```sh
# The engine and the libwebrtc path (the `livekit` crate) in one room:
# each sends a tone and must hear the other's: in the clear, encrypted under
# a shared key, over ICE-TCP alone, through TURN alone over UDP, TCP and
# TLS, and again after the engine's signal connection dropped and the
# session resumed, over UDP and over ICE-TCP, and after its publisher broke
# too, so it joined again (encrypted).
cargo test --profile fast -p icebreak-livekit --test live_libwebrtc -- --ignored --nocapture
# A camera libwebrtc publishes in H264 with simulcast, in the clear and
# encrypted under a shared key: a keyframe with its parameter sets first,
# frames after it, a keyframe within a second for a listener joining
# later, and the smallest layer for a 320×180 view; and a screen share, one
# layer, whose frames end when it's unsubscribed and come again when it's
# subscribed.
cargo test --profile fast -p icebreak-livekit --test live_video -- --ignored --nocapture
# A stereo track from one engine to another: 440 Hz on the left and 550 Hz
# on the right must arrive in two channels, each tone in its own. And an
# encrypted one, whose verdicts must follow the keys: the speaker's own
# MissingKey then Ok; the listener's MissingKey, DecryptionFailed under a
# wrong key, then Ok.
cargo test --profile fast -p icebreak-livekit --test live_stereo -- --ignored --nocapture
# Two disposable Matrix accounts through RustLiveKitTransport, with SFU tokens
# from the authorisation service and media under per-participant keys; and
# the token source a rejoin uses, which joins as the same participant.
cargo test --profile fast -p icebreak-matrix rust_webrtc -- --ignored --nocapture
# The engine sends video the program's encoder makes, through the
# transport's publication: a camera in three layers, in the clear and
# encrypted under a shared key, and a screen share in one. Another engine
# must decode a whole picture of the size it asks for (the full one, then
# 320×180), the first frame a keyframe, and a listener joining later a
# keyframe within a second (only a request makes one so soon); libwebrtc
# must show the full picture. Each prints when the viewer joined, was
# subscribed, got its first frame and the full picture.
cargo test --profile fast -p icebreak-matrix send_tests -- --ignored --nocapture --test-threads 1
# The screen shared as the call shares it: the test screen, made by Vulkan
# on the GPU that encodes and shared by a PipeWire source in the test as a
# compositor shares one, encoded on the GPU and published. Another engine
# must decode its four colours at 1280×720, and, as a watched share, into
# DMA-BUFs on a GPU that decodes H264 through VA-API; libwebrtc must show
# it at its rate. It needs a PipeWire daemon and a GPU that encodes H264.
cargo test --profile fast -p icebreak-matrix share_tests -- --ignored --nocapture --test-threads 1
# The camera on a link that narrows to 700 kbit/s and opens again, inside
# the stack's network namespace, where `tc` works without root and shapes
# only what goes to the server's media port. Each second it prints each
# layer's bitrate and what reaches a viewer at full size; the largest
# layer must pause within 15 s with the rest under 700 kbit/s, and come
# back within 20 s of the link opening.
cargo test --profile fast -p icebreak-matrix link_tests --no-run
ns=$(podman inspect icebreak-test-livekit-1 --format '{{.NetworkSettings.SandboxKey}}')
tc=$(nix build --no-link --print-out-paths "nixpkgs#iproute2^out")/bin/tc
nix develop path:./nix --command podman unshare nsenter --net="$ns" \
  env ICEBREAK_TC="$tc" <test binary> link_tests --ignored --nocapture
```

```sh
# The program's voice worker on the engine, both accounts in their own
# process, through virtual PulseAudio devices: encrypted audio both ways,
# mute, deafen, push to talk, a cancelled join and leaving.
scripts/test-voice --fast
# A remote camera on the engine: Bob, on libwebrtc in his own process
# (`filming_participant`, filming for ICEBREAK_TEST_FILM_SECONDS), publishes
# an encrypted H264 camera; Alice's voice worker shows it in Bob's tile,
# decoded at most 320×180 once the tile is that size.
cargo test --profile fast -p icebreak-matrix rust_engine_shows_a_remote_camera -- --ignored --nocapture
# The same with Bob's camera in VP8 (ICEBREAK_TEST_FILM_CODEC=vp8), as
# Element Call publishes it, decoded by libvpx; and, on Linux, with the
# window on a GPU (`..._camera_on_the_gpu`, `..._vp8_camera_on_the_gpu`),
# the pictures arriving as DMA-BUFs. Set LIBVA_DRIVERS_PATH to
# $ICEBREAK_IHD_DRIVERS:/run/opengl-driver/lib/dri to reach both GPUs.
cargo test --profile fast -p icebreak-matrix rust_engine_shows_a_ -- --ignored --nocapture --test-threads 1
# Bob shares his screen instead (ICEBREAK_TEST_FILM_SOURCE=screen; VP8 on
# Linux, which decodes on the CPU where the window has no GPU, as H264
# shares don't): Alice's voice worker offers it, unsubscribed, shows it once
# she watches, and again after she stops and watches again.
cargo test --profile fast -p icebreak-matrix rust_engine_watches_a_screen_share -- --ignored --nocapture
# Bob's process killed mid-call: his tile goes once the SFU lets him go,
# though his membership stands.
cargo test --profile fast -p icebreak-matrix a_crashed_participant_loses_their_tile -- --ignored --nocapture
# Alice's voice worker turns her camera on (the test pattern), off and on
# again: a self-view each time; Bob, on libwebrtc in his own process
# (`watching_participant`), decrypts it under her MatrixRTC key and shows
# it at 640×360.
cargo test --profile fast -p icebreak-matrix rust_engine_sends_its_camera -- --ignored --nocapture
# The program's camera code with pictures fed in: a 640×360 camera, then a
# 1280×720 one, which must come as a new track in three layers (the
# 320×180 view decodes 320×180); and a camera whose sender's session
# breaks beyond resuming, which must show again, at full size, to a viewer
# that stayed.
cargo test --profile fast -p icebreak-matrix camera_tests -- --ignored --nocapture --test-threads 1
```

`scripts/check --matrix` runs Clippy and the tests on the builds with
Matrix, which have the engine, and Clippy on `icebreak-matrix` with
`matrix-libwebrtc`. `scripts/test-voice --matrix-libwebrtc` runs the voice
test on libwebrtc.

## Removing libwebrtc

What still links libwebrtc (the `livekit` crate, `webrtc-sys` and
`webrtc-sys-build`, with LiveKit's prebuilt archive), and what the Rust side
lacks for each:

- **Matrix's libwebrtc engine** (`icebreak-matrix`, behind
  `matrix-libwebrtc`, which alone compiles it): `voice/connected.rs` and
  `voice/controls.rs` (the call, device switching through libwebrtc's audio
  device module, per-person volume through `webrtc-sys`), `video.rs`
  (cameras through libwebrtc tracks, sent from pooled `webrtc-sys`
  buffers), the libwebrtc half of `voice.rs`, and `calls/native.rs`, the
  call experiment's calls (`--call-experiment`) and its frame cryptor. The
  voice tests use its tone helpers. The engine lacks,
  of what this does: sharing the screen off Linux. It does more than libwebrtc's here: watching
  screen shares, and dropping a crashed participant's tile.
- **The vendored `matrix-rtc-livekit`**: `Call` (memberships, keys, the
  SFU's token) and its own transport over the LiveKit SDK (`session.rs`,
  `media.rs`, `transport_impl.rs`, the provider half of `keys.rs`), behind
  its `livekit` feature, which only `matrix-libwebrtc` turns on;
  `Call::session()` hands out the SDK's room. The engine uses only `Call`'s
  signalling and keys, through `media_backend`, and builds without the
  feature.
- **`icebreak-matrix`'s own dependencies**: `livekit`, `webrtc-sys`, `cxx`
  and `icebreak-audio`'s `livekit` feature, optional and turned on only by
  `matrix-libwebrtc`; the voice tests keep `livekit`, `webrtc-sys` and the
  vendored crate's `livekit` as dev-dependencies. `livekit-api` and
  `livekit-protocol` stay: the engine signals with them. The default Linux executable has no dependency on
  `webrtc-sys`. Other targets still reach it through the media crate.
- **The audio processing (APM)**: none at run time. Discord's calls and
  the engine run sonora's port of WebRTC's processing (`icebreak-audio`'s
  `processing`). `icebreak-audio`'s `livekit` feature serves only Matrix's
  libwebrtc engine: its device list (`audio_io/listing.rs`, named as
  libwebrtc names them), Icebreak's leveling inside libwebrtc's capture
  (`leveling.rs`) and libwebrtc's Java classes on Android. Its tests A/B
  sonora against libwebrtc's APM (`apm/tests.rs`), and `icebreak-opus`'s
  ropus against the archive's libopus (`libopus_ab.rs`): dev-dependencies.
- **Media outside Linux** still uses the archive's video codecs, libyuv,
  the Windows camera module and desktop capture on Windows and macOS.
  Linux uses standalone libraries, PipeWire and X11.
- **Interop tests**: `icebreak-livekit`'s live tests and the voice tests'
  helper processes (Bob in `voice/tests/`) use the LiveKit SDK as the other
  side, as dev-dependencies.
- `icebreak-discord-voice-net` names libwebrtc only in comments.

The deletion steps, in order:

1. In `icebreak-matrix`, delete the libwebrtc engine: `matrix-libwebrtc`,
   `voice/connected.rs`, `voice/controls.rs`, `video.rs`, `calls/native.rs`
   and the call experiment's calls, the libwebrtc half of `voice.rs`; make the engine's
   code unconditional (no `matrix-rust-webrtc` feature); drop `livekit`,
   `webrtc-sys` and `icebreak-audio/livekit`; move the voice tests' helper
   processes onto the engine, or keep the SDK as a dev-dependency.
2. Drop the vendored `matrix-rtc-livekit`'s `livekit` feature and its
   transport (or move to `matrix-rtc-core` and `matrix-rtc-media` directly).
3. Remove `icebreak-audio`'s `livekit` feature; turn the APM and libopus
   A/B tests into tests against recorded results, or drop them.
4. With #16 and #17, replace what `icebreak-media` and `icebreak-model`
   take from the archive (codecs, libyuv, camera and desktop capture).
5. Remove `livekit`, `webrtc-sys` and `webrtc-sys-build` from the workspace,
   `vendor/webrtc-sys` and `vendor/webrtc-sys-build` with their
   `[patch.crates-io]` entries, and the build's libwebrtc notes
   ([building](../building.md)); run `cargo machete` and `cargo audit`.
   Until the interop tests move, a test build still compiles the SDK.

## Licences

`icebreak-livekit` is GPL-3.0-or-later and depends on no MatrixRTC crate.
str0m, webrtc-rs's `rtc-turn` and their crates are MIT or Apache-2.0,
ropus BSD-3-Clause. The
transport in `icebreak-matrix` implements matrix-rust-rtc's traits
(AGPL-3.0-only or Element's commercial licence), which Icebreak already links
through the vendored `matrix-rtc-livekit`; it adds no new licence to the
build.
