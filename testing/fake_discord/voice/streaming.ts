// Go Live streams, watchers and sealing RTP.
import { existsSync, readFileSync } from "node:fs";
import { createCipheriv } from "node:crypto";
import { fixtures } from "../base/config.ts";
import type { Socket } from "../gateway/gateway.ts";
import { annexB, ivf, obus } from "./recordings.ts";
import { udp } from "./udp.ts";

export const recordings = {
  vp8: ivf(readFileSync(new URL("stream-vp8.ivf", fixtures))),
  h264: annexB(readFileSync(new URL("stream-h264.h264", fixtures))),
};

/** Bob's recording in H265, for viewers that decode it; an env's video has none. */
const h265Recording = annexB(readFileSync(new URL("stream-h265.h265", fixtures)), true);

/** And in AV1, for viewers that decode that. */
const av1Recording = obus(readFileSync(new URL("stream-av1.obu", fixtures)));

/** And in VP9. */
const vp9Recording = ivf(readFileSync(new URL("stream-vp9.ivf", fixtures)), true);

export let streamCodec: "vp8" | "vp9" | "h264" | "h265" | "av1" = "vp8";
export function setStreamCodec<T extends typeof streamCodec>(value: T): T {
  streamCodec = value;
  return value;
}

/** Another of testing/fixtures' recordings for Bob's stream, in its codec,
 *  such as a 10-bit one, after POST /_control/stream-recording. */
let other: {
  h264?: typeof recordings.h264; h265?: typeof h265Recording;
  av1?: typeof av1Recording; vp9?: typeof vp9Recording;
} = {};
/** Takes the recording named, or the usual ones for an empty name; false if
 *  there is none of that name. */
export function setStreamRecording(name: string) {
  if (!name) {
    other = {};
    return true;
  }
  const kind = /^stream-[a-z0-9-]+\.(h264|h265|obu|ivf)$/.exec(name)?.[1];
  const url = new URL(name, fixtures);
  if (!kind || !existsSync(url)) return false;
  const file = readFileSync(url);
  other = kind === "h264" ? { h264: annexB(file) }
    : kind === "h265" ? { h265: annexB(file, true) }
    : kind === "obu" ? { av1: obus(file) }
    : { vp9: ivf(file, true) };
  return true;
}

export let dropStreamCodecUpdate = false;
export function setDropStreamCodecUpdate<T extends typeof dropStreamCodecUpdate>(value: T): T {
  dropStreamCodecUpdate = value;
  return value;
}

/** The milliseconds a watched stream's pictures lag its sound by, as their
 *  sender reports say. */
let streamLag = 0;
export function setStreamLag(ms: number) {
  streamLag = ms;
}

/** Each packet of a watched stream's sound is held back by up to this many
 *  milliseconds, a different time each, as a link's jitter does. */
let streamJitter = 0;
export function setStreamJitter(ms: number) {
  streamJitter = ms;
}

/** An RTCP sender report: `ssrc`'s clock read `rtp` at `at`, in Unix
 *  milliseconds. */
function senderReport(ssrc: number, rtp: number, at: number) {
  const report = Buffer.alloc(28);
  report.set([0x80, 200, 0, 6]);
  report.writeUInt32BE(ssrc, 4);
  // NTP counts from 1900, in seconds and 2^32ths of one.
  report.writeUInt32BE(Math.floor(at / 1000) + 2_208_988_800, 8);
  report.writeUInt32BE(Math.floor(((at % 1000) / 1000) * 2 ** 32), 12);
  report.writeUInt32BE(rtp >>> 0, 16);
  return report;
}

/** A viewer of Bob's stream and what it was sent. */
export type Watcher = {
  stream: string; codec: string; framesSent: number; soundsSent: number; keyframeRequests: number; timer?: Timer;
  /** What it's sent, if not testing/fixtures' recording: an env's video,
   *  at its own frame rate. */
  recording?: typeof recordings & { fps?: number };
  /** What its connection went through; see `repairs`. */
  repairs: typeof repairs;
  /** Sends Bob's packet with this sequence number again, as RTX. */
  resend?: (sequence: number) => void;
};

export const watchers = new Map<number, Watcher>();

/** Each viewer's transport key, by its SSRC, to read its RTCP. */
export const viewerKeys = new Map<number, Buffer>();

/** What viewers' connections went through: a packet lost on the way and
 * one overtaken per stream watched, and what the viewers did about it. */
export const repairs = { dropped: 0, reordered: 0, nacks: 0, resent: 0, receiverReports: 0 };

/** Where each voice connection's UDP comes from, by its SSRC. */
export const peers = new Map<number, { address: string; port: number }>();

const PLAYOUT_DELAY = Buffer.from([0xbe, 0xde, 0x00, 0x01, 0x52, 0x00, 0x00, 0x00]);

/** 20 ms of Opus silence. */
export const OPUS_SILENCE = Buffer.from([0xf8, 0xff, 0xfe]);

/** Seals an RTP packet as "rtpsize" AES-GCM: header and extension preamble in the clear. */
export function sealRtp(packet: Buffer, key: Buffer, counter: number, clear = 16): Buffer {
  const nonce = Buffer.alloc(12);
  nonce.writeUInt32BE(counter >>> 0, 0);
  const cipher = createCipheriv("aes-256-gcm", key, nonce);
  cipher.setAAD(packet.subarray(0, clear));
  const sealed = Buffer.concat([cipher.update(packet.subarray(clear)), cipher.final()]);
  return Buffer.concat([packet.subarray(0, clear), sealed, cipher.getAuthTag(), nonce.subarray(0, 4)]);
}

/** Streams the recording to a viewer at 10 frames a second until it
 *  disconnects, or a camera's to a call: `camera`'s frames at 30 a second. */
export function streamTo(ws: Socket, key: Buffer, ssrc: number, watcher = watchers.get(ws.data.ssrc!)!, camera?: { units: Buffer[] }[]) {
  let frame = 0;
  let sequence = 1000;
  let soundSequence = 7000;
  let rtxSequence = 3000;
  let counter = 1;
  let picture = 0;
  const packet = (payload: Buffer, marker: boolean, timestamp: number, payloadType: number, from: number, number: number) => {
    const header = Buffer.alloc(12);
    header[0] = 0x90;
    header[1] = (marker ? 0x80 : 0) | payloadType;
    header.writeUInt16BE(number & 0xffff, 2);
    header.writeUInt32BE(timestamp >>> 0, 4);
    header.writeUInt32BE(from, 8);
    return sealRtp(Buffer.concat([header, PLAYOUT_DELAY, payload]), key, counter++);
  };
  // What was sent lately, to resend when the viewer asks.
  const history = new Map<number, { payload: Buffer; marker: boolean; timestamp: number; payloadType: number }>();
  let overtaken: Buffer | undefined;
  const send = (payload: Buffer, marker: boolean, timestamp: number, payloadType: number) => {
    const number = sequence++ & 0xffff;
    history.set(number, { payload, marker, timestamp, payloadType });
    history.delete((number - 1024) & 0xffff);
    const sealed = packet(payload, marker, timestamp, payloadType, ssrc, number);
    // As on the internet: one packet lost on the way, and one overtaken.
    if (number === 1003) return void watcher.repairs.dropped++;
    if (number === 1008) return void (overtaken = sealed);
    toViewer(sealed);
    if (overtaken) {
      toViewer(overtaken);
      overtaken = undefined;
      watcher.repairs.reordered++;
    }
  };
  // RFC 4588: on the RTX SSRC, the original sequence number first.
  watcher.resend = (number) => {
    const sent = history.get(number);
    if (!sent) return;
    const original = Buffer.alloc(2);
    original.writeUInt16BE(number);
    // Each video payload type's RTX is the one after it.
    const rtx = sent.payloadType + 1;
    toViewer(packet(Buffer.concat([original, sent.payload]), sent.marker, sent.timestamp, rtx, ssrc + 1, rtxSequence++));
    watcher.repairs.resent++;
  };
  // A viewer that went away refuses packets until its connection closes.
  const toViewer = (packet: Buffer) => {
    const peer = peers.get(ws.data.ssrc!);
    try {
      if (peer) udp.send(packet, peer.port, peer.address);
    } catch {
      // Nothing to do: the viewer's socket is already gone.
    }
  };
  // testing/fixtures' recording goes at 10 frames a second, as tests
  // expect; a camera at 30, and an env's video at the rate it was made at.
  const fps = camera ? 30 : (watcher.recording?.fps ?? 10);
  // Which 20 ms frame of sound is timed next.
  let sound = 0;
  // When the stream's clocks read zero.
  const began = Date.now();
  // A frame of Bob's sound, silence, as plain RTP like a call's audio.
  const sendSound = (frame: number, number: number) => {
    const header = Buffer.alloc(12);
    header[0] = 0x80;
    header[1] = 120;
    header.writeUInt16BE(number & 0xffff, 2);
    header.writeUInt32BE((frame * 960) >>> 0, 4);
    header.writeUInt32BE(ssrc - 1, 8);
    toViewer(sealRtp(Buffer.concat([header, OPUS_SILENCE]), key, counter++, 12));
    watcher.soundsSent++;
  };
  watcher.timer = setInterval(() => {
    const timestamp = frame * (90000 / fps);
    // A stream's sender reports, one a second for its picture and its sound:
    // each says what its clock reads now, so a picture and the sound captured
    // with it are stamped with the same time.
    if (watcher.stream !== "call" && frame % Math.round(fps) === 0) {
      const now = Date.now();
      toViewer(sealRtp(senderReport(ssrc, timestamp, now - streamLag), key, counter++, 8));
      toViewer(sealRtp(senderReport(ssrc - 1, (now - began) * 48, now), key, counter++, 8));
    }
    const recorded = watcher.recording ?? recordings;
    if (watcher.codec === "vp8") {
      const { data } = recorded.vp8[frame % recorded.vp8.length]!;
      for (let at = 0; at < data.length; at += 1100) {
        const descriptor = Buffer.from([at === 0 ? 0x90 : 0x80, 0x80, 0x80 | (picture >> 8), picture & 0xff]);
        send(Buffer.concat([descriptor, data.subarray(at, at + 1100)]), at + 1100 >= data.length, timestamp, 105);
      }
      picture = (picture + 1) & 0x7fff;
    } else if (watcher.codec === "vp9") {
      // RFC 9628, non-flexible with one layer: I with a 15-bit picture ID,
      // P on a frame that predicts from earlier ones, B and E on its first
      // and last packets.
      const vp9 = other.vp9 ?? vp9Recording;
      const { data, keyframe } = vp9[frame % vp9.length]!;
      for (let at = 0; at < data.length; at += 1100) {
        const end = at + 1100 >= data.length;
        const flags = 0x80 | (keyframe ? 0 : 0x40) | (at === 0 ? 0x08 : 0) | (end ? 0x04 : 0);
        const descriptor = Buffer.from([flags, 0x80 | (picture >> 8), picture & 0xff]);
        send(Buffer.concat([descriptor, data.subarray(at, at + 1100)]), end, timestamp, 109);
      }
      picture = (picture + 1) & 0x7fff;
    } else if (watcher.codec === "av1") {
      // AOM's RTP payload format, an OBU element to a packet, or a large
      // one in fragments: W of 1, Z and Y marking fragments, and N on a
      // keyframe's first packet, which starts with its sequence header.
      const av1 = other.av1 ?? av1Recording;
      const { elements, keyframe } = av1[frame % av1.length]!;
      elements.forEach((element, index) => {
        const last = index === elements.length - 1;
        for (let at = 0; at < element.length; at += 1100) {
          const end = at + 1100 >= element.length;
          const header = 0x10 | (at > 0 ? 0x80 : 0) | (end ? 0 : 0x40) | (keyframe && index === 0 && at === 0 ? 0x08 : 0);
          send(Buffer.concat([Buffer.from([header]), element.subarray(at, at + 1100)]), last && end, timestamp, 107);
        }
      });
    } else if (watcher.codec === "h265") {
      // RFC 7798: whole NAL units, or fragmentation units (type 49) with
      // the unit's type in their header.
      const h265 = other.h265 ?? h265Recording;
      const { units } = h265[frame % h265.length]!;
      units.forEach((unit, index) => {
        const last = index === units.length - 1;
        if (unit.length <= 1100) return send(unit, last, timestamp, 103);
        for (let at = 2; at < unit.length; at += 1100) {
          const start = at === 2 ? 0x80 : 0;
          const end = at + 1100 >= unit.length ? 0x40 : 0;
          const header = Buffer.from([(unit[0]! & 0x81) | (49 << 1), unit[1]!, start | end | ((unit[0]! >> 1) & 0x3f)]);
          send(Buffer.concat([header, unit.subarray(at, at + 1100)]), last && end !== 0, timestamp, 103);
        }
      });
    } else {
      const h264 = camera ?? other.h264 ?? recorded.h264;
      const { units } = h264[frame % h264.length]!;
      units.forEach((unit, index) => {
        const last = index === units.length - 1;
        if (unit.length <= 1100) return send(unit, last, timestamp, 101);
        for (let at = 1; at < unit.length; at += 1100) {
          const start = at === 1 ? 0x80 : 0;
          const end = at + 1100 >= unit.length ? 0x40 : 0;
          const fragment = Buffer.from([(unit[0]! & 0xe0) | 28, start | end | (unit[0]! & 0x1f)]);
          send(Buffer.concat([fragment, unit.subarray(at, at + 1100)]), last && end !== 0, timestamp, 101);
        }
      });
    }
    watcher.framesSent++;
    // Bob's audio SSRC sends a frame of sound every 20 ms, once the frame's
    // sound is over: those of the next tick are timed here. A camera has no
    // sound of its own.
    const due = watcher.stream === "call" ? 0 : (Date.now() - began + 1000 / fps) / 20;
    for (; sound + 1 <= due; sound++) {
      const wait = began + (sound + 1) * 20 - Date.now() + Math.random() * streamJitter;
      setTimeout(sendSound, Math.max(0, wait), sound, soundSequence++);
    }
    frame++;
  }, 1000 / fps);
}
