// What the client sends on the voice gateway.
import { ALICE, args, world } from "../base/config.ts";
import { streamOf } from "./voice_state.ts";
import type { Socket } from "../gateway/gateway.ts";
import {
  callAudio,
  callSessions,
  MOVED_VOICE_TOKEN,
  received,
  receivedAudio,
  receivedRtx,
  resumedKeys,
  setSsrcs,
  ssrcs,
  streamRecovery,
  streamSessions,
  VOICE_TOKEN,
  voiceIdentifies,
  voiceLink,
  voiceRecovery,
  voiceSockets,
  voiceToken,
  type Received,
} from "./voice_types.ts";
import { callCodecs, callWants, filmingFor, offerCamera, receiveCallCamera, sendCameras } from "./cameras.ts";
import { dropStreamCodecUpdate, repairs, streamCodec, streamTo, viewerKeys, watchers } from "./streaming.ts";
import { chooseStreamCodec, videoOffers } from "./rtp.ts";
import { udp } from "./udp.ts";

export function voiceMessage(ws: Socket, text: string) {
  let payload: { op?: number; d?: any };
  try {
    payload = JSON.parse(text);
  } catch {
    return;
  }
  const d = payload.d ?? {};
  const reply = (op: number, data: unknown) => ws.send(JSON.stringify({ op, d: data }));
  if (ws.data.silent) return;
  if (payload.op === 7) {
    voiceRecovery.resumes++;
    if (voiceRecovery.holdResume) return;
  }
  if (voiceRecovery.failures > 0 && (payload.op === 7 ||
      (payload.op === 0 && !String(d.token).startsWith("stream-token-")))) {
    voiceRecovery.failures--;
    ws.close(4015, "Voice server crashed.");
    return;
  }
  switch (payload.op) {
    case 0: // Identify
      if (d.token !== VOICE_TOKEN && d.token !== MOVED_VOICE_TOKEN && !String(d.token).startsWith("stream-token-") && !String(d.token).startsWith("call-token-")) {
        ws.close(4004, "Authentication failed.");
        return;
      }
      // A DM call identifies with its channel for the server.
      if (String(d.token).startsWith("call-token-") && d.server_id !== String(d.token).slice("call-token-".length)) {
        ws.close(4006, "Session is no longer valid.");
        return;
      }
      if (d.token === VOICE_TOKEN && voiceToken !== VOICE_TOKEN) {
        ws.close(4006, "Session is no longer valid.");
        return;
      }
      ws.data.ssrc = setSsrcs(ssrcs + (3));
      ws.data.voiceToken = String(d.token);
      voiceIdentifies.push(String(d.token));
      if (d.token === MOVED_VOICE_TOKEN) {
        for (const old of voiceSockets) if (old.data.voiceToken === VOICE_TOKEN) old.close(4014, "Disconnected.");
      }
      if (String(d.token).startsWith("stream-token-")) {
        ws.data.stream = String(d.token).slice("stream-token-".length);
        streamSessions.set(String(d.token), ws.data.ssrc);
        streamRecovery.identifies++;
      } else callSessions.set(String(d.session_id), ws.data.ssrc);
      reply(2, {
        ssrc: ws.data.ssrc,
        ip: args["voice-address"] ?? args.host,
        port: udp.port,
        modes: ["aead_aes256_gcm_rtpsize", "aead_xchacha20_poly1305_rtpsize"],
        ...(d.video
          ? { streams: [{ type: "video", rid: "100", ssrc: ws.data.ssrc + 1, rtx_ssrc: ws.data.ssrc + 2, active: false, quality: 100 }] }
          : {}),
      });
      break;
    case 1: {
      // Select protocol
      const key = Buffer.from(crypto.getRandomValues(new Uint8Array(32)));
      // A streamer gets the video codec it offered to encode, by priority.
      const offered = ((d.codecs ?? []) as { name: string; type: string; priority: number; payload_type: number; encode?: boolean }[])
        .filter((codec) => codec.type === "video" && codec.encode !== false)
        .sort((a, b) => a.priority - b.priority)[0];
      if (ws.data.stream && ws.data.ssrc) {
        const record: Received = {
          stream: ws.data.stream, key, mode: d.data?.mode, announced: null,
          codec: offered?.name ?? "VP8", payloadType: offered?.payload_type ?? 105,
          offers: videoOffers(d.codecs), socket: ws,
          packets: 0, undecryptable: 0, unattached: 0, frames: 0, keyframes: 0, width: 0, height: 0,
          av1Packets: 0, av1ValidPackets: 0, av1MalformedPackets: 0, av1Frames: 0,
          av1Markers: 0, av1FragmentedPackets: 0, av1Obus: 0,
          senderReports: 0, reportedPackets: 0,
          audioPackets: 0, audioLargest: 0, audioUndecryptable: 0, audioSenderReports: 0, speaking: null,
          ssrc: ws.data.ssrc, rtcpCounter: 1, nacked: null, retransmitted: 0, badRetransmissions: 0,
          lastRtxPayloadType: null,
        };
        received.set(ws.data.ssrc + 1, record);
        receivedAudio.set(ws.data.ssrc, record);
        receivedRtx.set(ws.data.ssrc + 2, record);
      }
      if (!ws.data.stream && ws.data.ssrc) {
        ws.data.callKey = key;
        const decodes = ((d.codecs ?? []) as { name: string; type: string; priority: number; decode?: boolean }[])
          .filter((codec) => codec.type === "video" && codec.decode !== false)
          .sort((a, b) => a.priority - b.priority)
          .map((codec) => codec.name);
        callCodecs.set(ws.data.ssrc, { name: offered?.name ?? "VP8", payloadType: offered?.payload_type ?? 105, decodes });
        callAudio.set(ws.data.ssrc, { token: ws.data.voiceToken ?? "", packets: 0, undecryptable: 0, silent: 0, voiced: 0, speaking: [], resumed: 0, lost: 0, rtcpCounter: 1 << 20 });
      }
      const watching = ws.data.stream && !ws.data.stream.endsWith(`:${ALICE}`);
      // Discord sends a viewer H265, AV1 or VP9 only when its client
      // decodes it, and H264 instead, as it chooses for every viewer of a
      // stream.
      const decodesIt = ((d.codecs ?? []) as { name: string; decode?: boolean }[])
        .some((codec) => codec.name.toLowerCase() === streamCodec && codec.decode !== false);
      const watched = ["h265", "av1", "vp9"].includes(streamCodec) && !decodesIt ? "h264" : streamCodec;
      const codec = watching ? watched : (offered?.name ?? "VP8").toLowerCase();
      reply(4, { mode: d.data?.mode, secret_key: [...key], dave_protocol_version: 0, audio_codec: "opus", video_codec: codec.toUpperCase() });
      if (watching && ws.data.ssrc) {
        // The streamer's SSRCs, as Discord announces another client's video.
        const bob = 5000;
        reply(12, {
          user_id: streamOf(ws.data.stream!).user, audio_ssrc: bob, video_ssrc: bob + 1,
          streams: [{ type: "video", rid: "100", ssrc: bob + 1, rtx_ssrc: bob + 2, active: true, quality: 100 }],
        });
        watchers.set(ws.data.ssrc, {
          stream: ws.data.stream!, codec, framesSent: 0, soundsSent: 0, keyframeRequests: 0, repairs,
          recording: world?.recordings.get(ws.data.stream!),
        });
        viewerKeys.set(ws.data.ssrc, key);
        ws.data.waiting = { key, ssrc: bob + 1 };
      }
      if (ws.data.callKey) for (const name of filmingFor(ws)) offerCamera(ws, name, true);
      break;
    }
    case 15: { // Media sink wants: Discord forwards video only to those who ask.
      const waiting = ws.data.waiting;
      if (waiting && Number(d.any) > 0) {
        ws.data.waiting = undefined;
        streamTo(ws, waiting.key, waiting.ssrc);
      }
      if (ws.data.callKey && ws.data.ssrc) {
        callWants.set(ws.data.ssrc, d);
        sendCameras(ws, d);
      }
      break;
    }
    case 5: { // Speaking: a stream's sound is marked as soundshare.
      const stream = ws.data.ssrc ? receivedAudio.get(ws.data.ssrc) : undefined;
      if (stream) stream.speaking = Number(d.speaking);
      const call = ws.data.ssrc ? callAudio.get(ws.data.ssrc) : undefined;
      if (call) call.speaking.push(Number(d.speaking));
      break;
    }
    case 7: { // Resume: the session carries on, with its SSRC and key.
      if (String(d.token).startsWith("stream-token-")) {
        // A stream's too, with what the fake received of it so far, or
        // the viewer's video going on.
        const ssrc = streamSessions.get(String(d.token));
        const record = ssrc ? received.get(ssrc + 1) : undefined;
        const watcher = ssrc ? watchers.get(ssrc) : undefined;
        streamRecovery.resumes++;
        if (!ssrc || !(record || watcher) || streamRecovery.refuse) {
          if (watcher) clearInterval(watcher.timer);
          ws.close(4006, "Session is no longer valid.");
          return;
        }
        ws.data.ssrc = ssrc;
        ws.data.voiceToken = String(d.token);
        ws.data.stream = record?.stream ?? watcher!.stream;
        if (record) record.socket = ws;
        reply(9, null);
        break;
      }
      const ssrc = callSessions.get(String(d.session_id));
      const old = ssrc ? [...voiceSockets].find((other) => other !== ws && other.data.ssrc === ssrc) : undefined;
      const call = ssrc ? callAudio.get(ssrc) : undefined;
      if (!ssrc || !call || String(d.token) !== call.token) {
        ws.close(4006, "Session is no longer valid.");
        return;
      }
      ws.data.ssrc = ssrc;
      ws.data.voiceToken = call.token;
      ws.data.callKey = old?.data.callKey ?? [...voiceSockets].find((other) => other.data.callKey && other.data.ssrc === ssrc)?.data.callKey ?? resumedKeys.get(ssrc);
      call.resumed++;
      reply(9, null);
      // The session still has the cameras on, sent again once asked for.
      for (const name of filmingFor(ws)) offerCamera(ws, name, false);
      break;
    }
    case 14: { // Session update: the codecs a streamer offers now
      const record = ws.data.stream && ws.data.ssrc ? received.get(ws.data.ssrc + 1) : undefined;
      if (record) {
        record.offers = videoOffers(d.codecs);
        if (!dropStreamCodecUpdate) chooseStreamCodec(record);
      }
      break;
    }
    case 12: { // Video attributes
      const stream = received.get(d.video_ssrc);
      if (stream) {
        const layer = d.streams?.[0];
        stream.announced = layer?.max_resolution ?? null;
        stream.maxFramerate = layer?.max_framerate;
      }
      if (ws.data.callKey && ws.data.ssrc) receiveCallCamera(ws, d);
      break;
    }
    case 3: // Heartbeat
      if (voiceLink.ping) setTimeout(() => reply(6, d), voiceLink.ping);
      else reply(6, d);
      break;
    default: // Speaking and client details need no answer.
      break;
  }
}
