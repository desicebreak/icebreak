// Opening and checking what a client sends over RTP.
import { createDecipheriv } from "node:crypto";
import { streams } from "./voice_state.ts";
import { received, voiceLink, voiceSockets, type CallAudio, type Received } from "./voice_types.ts";
import { callCameras } from "./cameras.ts";
import { OPUS_SILENCE, peers, sealRtp } from "./streaming.ts";
import { av1Keyframe, h264Keyframe, h265Keyframe, validateAv1Payload, vp8Keyframe } from "./codecs.ts";
import { udp } from "./udp.ts";
import { assembleKeyframe } from "./keyframes.ts";

/** Opens an "rtpsize" AES-GCM packet: the header is authenticated, the rest encrypted. */
export function openRtp(packet: Buffer, key: Buffer, rtcp = false): Buffer | undefined {
  // RTCP keeps its header and sender SSRC in the clear.
  const clear = rtcp ? 8 : 12 + (packet[0]! & 0x0f) * 4 + (packet[0]! & 0x10 ? 4 : 0);
  if (packet.length < clear + 20) return undefined;
  const nonce = Buffer.alloc(12);
  packet.copy(nonce, 0, packet.length - 4);
  const decipher = createDecipheriv("aes-256-gcm", key, nonce);
  decipher.setAAD(packet.subarray(0, clear));
  decipher.setAuthTag(packet.subarray(packet.length - 20, packet.length - 4));
  try {
    return Buffer.concat([packet.subarray(0, clear), decipher.update(packet.subarray(clear, packet.length - 20)), decipher.final()]);
  } catch {
    return undefined;
  }
}

/** A decrypted RTP packet's one-byte extensions by id, and where its payload starts. */
function rtpExtensions(plain: Buffer): { extensions: Map<number, Buffer>; at: number } {
  let at = 12 + (plain[0]! & 0x0f) * 4;
  const extensions = new Map<number, Buffer>();
  if (plain[0]! & 0x10) {
    const end = at + 4 + plain.readUInt16BE(at + 2) * 4;
    // One-byte elements: id and length minus one, then the value; zeros pad.
    for (let element = at + 4; element < end; ) {
      const id = plain[element]! >> 4;
      if (id === 0) {
        element++;
        continue;
      }
      const length = (plain[element]! & 0x0f) + 1;
      extensions.set(id, plain.subarray(element + 1, element + 1 + length));
      element += 1 + length;
    }
    at = end;
  }
  return { extensions, at };
}

/** Sends the streamer a generic NACK (RTCP 205, format 1) for one video packet. */
function nack(stream: Received, sequence: number) {
  const peer = peers.get(stream.ssrc);
  if (!peer) return;
  stream.nacked = sequence;
  const packet = Buffer.alloc(16);
  packet[0] = 0x81;
  packet[1] = 205;
  packet.writeUInt16BE(3, 2);
  packet.writeUInt32BE(1, 4);
  packet.writeUInt32BE(stream.ssrc + 1, 8);
  packet.writeUInt16BE(sequence, 12);
  udp.send(sealRtp(packet, stream.key, stream.rtcpCounter++, 8), peer.port, peer.address);
}

/** Checks a resent packet: the RTX payload type, the NACKed sequence number
 * before the payload, and the repaired stream id in place of the stream id. */
export function receiveRtx(stream: Received, packet: Buffer) {
  const plain = openRtp(packet, stream.key);
  const { extensions, at } = plain ? rtpExtensions(plain) : { extensions: new Map<number, Buffer>(), at: 0 };
  stream.lastRtxPayloadType = plain ? (plain[1]! & 0x7f) : null;
  const good =
    plain &&
    (plain[1]! & 0x7f) === stream.payloadType + 1 &&
    extensions.get(12)?.toString() === "100" &&
    !extensions.has(11) &&
    plain.readUInt16BE(at) === stream.nacked;
  if (good) stream.retransmitted++;
  else stream.badRetransmissions++;
}

/** Counts a packet of a stream's sound: Opus, payload type 120. */
export function receiveAudio(stream: Received, packet: Buffer) {
  stream.audioPackets++;
  const plain = stream.mode === "aead_aes256_gcm_rtpsize" ? openRtp(packet, stream.key) : undefined;
  if (!plain || (plain[1]! & 0x7f) !== 120) stream.audioUndecryptable++;
  else stream.audioLargest = Math.max(stream.audioLargest, plain.length - rtpExtensions(plain).at);
}

/** Counts a call's Opus packet, and its silent frames. */
export function receiveCallAudio(call: CallAudio, ssrc: number, packet: Buffer) {
  call.packets++;
  const key = [...voiceSockets].find((ws) => ws.data.ssrc === ssrc)?.data.callKey;
  const plain = key ? openRtp(packet, key) : undefined;
  if (!plain || (plain[1]! & 0x7f) !== 120) {
    call.undecryptable++;
    return;
  }
  const opus = plain.subarray(rtpExtensions(plain).at);
  if (opus.equals(OPUS_SILENCE)) call.silent++;
  else if (opus.length > 3) call.voiced++;
  reportCallAudio(call, ssrc, key!, plain.readUInt16BE(2));
}

/** Every 50 packets, a receiver report (RTCP 201) about the call's audio
 * from the server, encrypted as its other RTCP: the packets lost so far,
 * with /_control/voice-link's share of those since the last, and the highest
 * sequence number received, extended. */
function reportCallAudio(call: CallAudio, ssrc: number, key: Buffer, sequence: number) {
  const last = call.highest ?? sequence;
  const highest = last + ((sequence - (last & 0xffff) + 0x10000) % 0x10000);
  call.highest = highest;
  call.reported ??= highest;
  const expected = highest - call.reported;
  if (expected < 50) return;
  const lost = Math.round((expected * voiceLink.loss) / 100);
  call.lost += lost;
  call.reported = highest;
  const peer = peers.get(ssrc);
  if (!peer) return;
  const packet = Buffer.alloc(32);
  packet[0] = 0x81;
  packet[1] = 201;
  packet.writeUInt16BE(7, 2);
  packet.writeUInt32BE(1, 4);
  packet.writeUInt32BE(ssrc, 8);
  packet.writeUInt32BE(((Math.min(255, Math.round((lost * 256) / expected)) << 24) | call.lost) >>> 0, 12);
  packet.writeUInt32BE(highest >>> 0, 16);
  udp.send(sealRtp(packet, key, call.rtcpCounter++, 8), peer.port, peer.address);
}

/** A streamer's video codecs from select protocol or session update, most wanted first. */
export function videoOffers(codecs: unknown): Received["offers"] {
  return ((codecs ?? []) as { name: string; type: string; priority: number; payload_type: number; encode?: boolean }[])
    .filter((codec) => codec.type === "video")
    .sort((a, b) => a.priority - b.priority)
    .map((codec) => ({ name: codec.name, payloadType: codec.payload_type, encode: codec.encode !== false }));
}

/** Discord's choice of a streamer's codec: the most wanted it can encode
 * that every viewer decodes, or else its most wanted. A change goes to the
 * streamer as op 14. */
export function chooseStreamCodec(record: Received) {
  const stream = streams.get(record.stream);
  const encodable = record.offers.filter((offer) => offer.encode);
  const pick = encodable.find((offer) => [...(stream?.viewers ?? [])]
    .every((id) => stream?.decodes?.get(id)?.includes(offer.name) ?? true)) ?? encodable[0];
  if (!pick || pick.name === record.codec) return;
  record.codec = pick.name;
  record.payloadType = pick.payloadType;
  record.socket?.send(JSON.stringify({ op: 14, d: { video_codec: pick.name } }));
}

/** Counts video packets and validates AV1 RTP aggregation/OBU framing. */
export function receiveVideo(packet: Buffer) {
  const ssrc = packet.readUInt32BE(8);
  const stream = received.get(ssrc) ?? callCameras.get(ssrc);
  if (!stream) return;
  stream.packets++;
  const plain = stream.mode === "aead_aes256_gcm_rtpsize" ? openRtp(packet, stream.key) : undefined;
  if (!plain || (plain[1]! & 0x7f) !== stream.payloadType) {
    stream.undecryptable++;
    return;
  }
  const { extensions, at } = rtpExtensions(plain);
  const transportSequence = extensions.get(5);
  if (extensions.get(11)?.toString() !== "100" || (transportSequence && transportSequence.length !== 2)) {
    stream.unattached++;
    return;
  }
  // Report the first packet lost, as a viewer would, to see it resent.
  if (stream.nacked === null) nack(stream, plain.readUInt16BE(2));
  const payload = plain.subarray(at);
  const marker = Boolean(plain[1]! & 0x80);
  if (stream.codec === "AV1") {
    stream.av1Packets++;
    if (marker) stream.av1Markers++;
    const checked = validateAv1Payload(stream, payload, plain.readUInt32BE(4), marker);
    if (checked.valid) {
      stream.av1ValidPackets++;
      stream.av1Obus += checked.completedObus;
      if (payload[0]! & 0xc0) stream.av1FragmentedPackets++;
      if (marker) stream.av1Frames++;
    } else {
      stream.av1MalformedPackets++;
    }
  }
  const size = stream.codec === "H264" ? h264Keyframe(payload)
    : stream.codec === "H265" ? h265Keyframe(payload)
    : stream.codec === "AV1" ? av1Keyframe(payload)
    : vp8Keyframe(payload);
  if (size) {
    stream.keyframes++;
    [stream.width, stream.height] = size;
  }
  if (marker) stream.frames++;
  assembleKeyframe(stream, stream.codec, payload, plain.readUInt16BE(2), plain.readUInt32BE(4), marker);
}
