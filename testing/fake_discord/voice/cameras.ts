// Cameras in calls.
import { readFileSync } from "node:fs";
import { ALICE } from "../base/config.ts";
import { users } from "../base/users.ts";
import { voice } from "./voice_state.ts";
import type { Socket } from "../gateway/gateway.ts";
import { BOB_AUDIO_SSRC, receivedRtx, type Received } from "./voice_types.ts";
import { annexB } from "./recordings.ts";
import { streamTo, viewerKeys, type Watcher } from "./streaming.ts";

/** Who can film in calls, by their name in POST /_control/camera: their
 *  audio SSRC, which their video's and RTX's follow. */
export const filmers: Record<string, { user: string; ssrc: number }> = {
  bob: { user: users.bob.id, ssrc: BOB_AUDIO_SSRC },
  carol: { user: users.carol.id, ssrc: BOB_AUDIO_SSRC + 10 },
  dave: { user: users.dave.id, ssrc: BOB_AUDIO_SSRC + 20 },
};

/** The video codec each call connection offered to encode, and its payload
 *  type, by its SSRC; a resumed session keeps it. */
export const callCodecs = new Map<number, { name: string; payloadType: number; decodes: string[] }>();

/** The codec every camera is sent in whatever a viewer decodes, as when a
 *  sender insists on it; set by POST /_control/camera?codec=, or off with
 *  ?codec=. */
export const forcedCamera = { codec: undefined as string | undefined };

/** What each call connection last asked for with op 15, by its SSRC. */
export const callWants = new Map<number, unknown>();

/** Alice's camera in calls, by its video SSRC: what came, as for a stream. */
export const callCameras = new Map<number, Received & { stops: number }>();

/** Each camera sent to a call, by the call's SSRC and the camera's video SSRC. */
export const cameraWatchers = new Map<string, Watcher & { sending: boolean }>();

/** What calls watching cameras went through; see `repairs`. */
export const cameraRepairs = { dropped: 0, reordered: 0, nacks: 0, resent: 0, receiverReports: 0 };

/** A camera recording other than testing/fixtures', for measuring: an H264
 *  Annex B file with access unit delimiters, sent at 30 frames a second. */
const cameraRecording = process.env.FAKE_DISCORD_CAMERA ? annexB(readFileSync(process.env.FAKE_DISCORD_CAMERA)) : undefined;

/** The channel a call connection is for. */
export function callChannel(ws: Socket): string | undefined {
  const token = ws.data.voiceToken ?? "";
  return token.startsWith("call-token-") ? token.slice("call-token-".length) : voice.get(ALICE)?.channel;
}

/** Who films in the channel of the call on `ws`. */
export function filmingFor(ws: Socket): string[] {
  return Object.keys(filmers).filter((name) => {
    const state = voice.get(filmers[name]!.user);
    return !!state?.self_video && state.channel === callChannel(ws);
  });
}

/** Tells the call on `ws` about `name`'s camera with op 12, as Discord tells
 *  each client of another's, or quietly notes it on a resumed session. */
export function offerCamera(ws: Socket, name: string, announce: boolean) {
  (ws.data.cameras ??= new Set()).add(name);
  if (!announce) return;
  const { user, ssrc } = filmers[name]!;
  ws.send(JSON.stringify({
    op: 12,
    d: {
      user_id: user, audio_ssrc: ssrc, video_ssrc: ssrc + 1, rtx_ssrc: ssrc + 2,
      streams: [{ type: "video", rid: "100", ssrc: ssrc + 1, rtx_ssrc: ssrc + 2, active: true, quality: 100 }],
    },
  }));
}

/** `name`'s camera went off: the call on `ws` hears so, and stops getting it. */
export function withdrawCamera(ws: Socket, name: string) {
  const { user, ssrc } = filmers[name]!;
  ws.data.cameras?.delete(name);
  stopCamera(ws, ssrc + 1);
  ws.send(JSON.stringify({ op: 12, d: { user_id: user, audio_ssrc: ssrc, video_ssrc: 0, rtx_ssrc: 0, streams: [] } }));
}

export function stopCamera(ws: Socket, video: number) {
  const watcher = cameraWatchers.get(`${ws.data.ssrc}:${video}`);
  if (watcher?.sending) {
    clearInterval(watcher.timer);
    watcher.sending = false;
  }
}

/** Sends each camera the call on `ws` asks for with op 15, at any quality,
 *  and stops those it asks for at none. */
export function sendCameras(ws: Socket, wants: any) {
  for (const name of ws.data.cameras ?? []) {
    const video = filmers[name]!.ssrc + 1;
    const quality = Number(wants[String(video)] ?? wants.any ?? 0);
    const id = `${ws.data.ssrc}:${video}`;
    let watcher = cameraWatchers.get(id);
    if (quality > 0 && !watcher?.sending) {
      const codec = cameraCodec(ws.data.ssrc!);
      watcher ??= { stream: "call", codec, framesSent: 0, soundsSent: 0, keyframeRequests: 0, repairs: cameraRepairs, sending: false };
      watcher.codec = codec;
      cameraWatchers.set(id, watcher);
      watcher.sending = true;
      viewerKeys.set(ws.data.ssrc!, ws.data.callKey!);
      streamTo(ws, ws.data.callKey!, video, watcher, cameraRecording);
    } else if (quality === 0) {
      stopCamera(ws, video);
    }
  }
}

/** Alice announced her camera in a call with op 12, or its end with a zero
 *  video SSRC: what follows on that SSRC is counted as a stream's video is. */
export function receiveCallCamera(ws: Socket, d: any) {
  const ssrc = ws.data.ssrc!;
  const video = Number(d.video_ssrc ?? 0);
  if (video === 0) {
    for (const camera of callCameras.values()) if (camera.ssrc === ssrc) camera.stops++;
    return;
  }
  if (callCameras.has(video)) return;
  const codec = callCodecs.get(ssrc) ?? { name: "VP8", payloadType: 105, decodes: [] };
  const record = {
    stream: `call:${ws.data.voiceToken}`, key: ws.data.callKey!, mode: "aead_aes256_gcm_rtpsize",
    announced: d.streams?.[0]?.max_resolution ?? null,
    codec: codec.name, payloadType: codec.payloadType,
    packets: 0, undecryptable: 0, unattached: 0, frames: 0, keyframes: 0, width: 0, height: 0,
    av1Packets: 0, av1ValidPackets: 0, av1MalformedPackets: 0, av1Frames: 0,
    av1Markers: 0, av1FragmentedPackets: 0, av1Obus: 0,
    senderReports: 0, reportedPackets: 0,
    audioPackets: 0, audioLargest: 0, audioUndecryptable: 0, audioSenderReports: 0, speaking: null,
    ssrc, rtcpCounter: 1, nacked: null, retransmitted: 0, badRetransmissions: 0, stops: 0,
    lastRtxPayloadType: null,
  };
  callCameras.set(video, record);
  receivedRtx.set(Number(d.rtx_ssrc ?? video + 1), record);
}

/** The codec a camera is sent to the call connection `ssrc` in: as Discord
 *  picks one every viewer decodes, the viewer's most wanted, or what it
 *  encodes when it decodes no video at all. */
export function cameraCodec(ssrc: number): string {
  const call = callCodecs.get(ssrc);
  // FAKE_DISCORD_CAMERA is an H264 file, so its cameras are H264.
  return (forcedCamera.codec ?? (cameraRecording ? "H264" : call?.decodes[0]) ?? call?.name ?? "VP8").toLowerCase();
}
