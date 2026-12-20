// Bob, Carol and Dave speaking in a call.
import { users } from "../base/users.ts";
import type { Socket } from "../gateway/gateway.ts";
import { BOB_AUDIO_SSRC } from "./voice_types.ts";
import { voiceTone } from "./recordings.ts";
import { callWants } from "./cameras.ts";
import { OPUS_SILENCE, peers, sealRtp } from "./streaming.ts";
import { udp } from "./udp.ts";

/** Bob says the tone in Alice's call on `ws`, 20 ms a packet, then five
 *  silent frames, marking himself speaking with op 5 first. */
export function bobSpeaks(ws: Socket) {
  const key = ws.data.callKey;
  const peer = ws.data.ssrc ? peers.get(ws.data.ssrc) : undefined;
  if (!key || !peer) return false;
  ws.send(JSON.stringify({ op: 5, d: { user_id: users.bob.id, ssrc: BOB_AUDIO_SSRC, speaking: 1 } }));
  const frames = [...voiceTone, ...Array(5).fill(OPUS_SILENCE)];
  let index = 0;
  let counter = 1;
  const sequence = 20_000;
  const timer = setInterval(() => {
    if (index >= frames.length || ws.readyState !== 1) {
      clearInterval(timer);
      return;
    }
    const header = Buffer.alloc(12);
    header[0] = 0x80;
    header[1] = 120 | (index === 0 ? 0x80 : 0);
    header.writeUInt16BE((sequence + index) & 0xffff, 2);
    header.writeUInt32BE(index * 960, 4);
    header.writeUInt32BE(BOB_AUDIO_SSRC, 8);
    // As Discord's SFU does, op 15 stops any stream it wants at 0, sound
    // as well as video.
    const wants: any = callWants.get(ws.data.ssrc!) ?? {};
    if (Number(wants[String(BOB_AUDIO_SSRC)] ?? wants.any ?? 100) > 0) {
      udp.send(sealRtp(Buffer.concat([header, frames[index]!]), key, counter++, 12), peer.port, peer.address);
    }
    index++;
  }, 20);
  return true;
}

/** The calls Bob, Carol and Dave speak in without pause: one timer each. */
export const speakerTimers: ReturnType<typeof setInterval>[] = [];

export function speakersStart(ws: Socket) {
  const key = ws.data.callKey;
  const peer = ws.data.ssrc ? peers.get(ws.data.ssrc) : undefined;
  if (!key || !peer) return false;
  const speakers = [users.bob, users.carol, users.dave].map((user, n) => ({ user, ssrc: BOB_AUDIO_SSRC + 1000 + n }));
  for (const { user, ssrc } of speakers) {
    ws.send(JSON.stringify({ op: 5, d: { user_id: user.id, ssrc, speaking: 1 } }));
  }
  let index = 0;
  let counter = 1;
  const timer = setInterval(() => {
    if (ws.readyState !== 1) {
      clearInterval(timer);
      return;
    }
    const wants: any = callWants.get(ws.data.ssrc!) ?? {};
    for (const { ssrc } of speakers) {
      const header = Buffer.alloc(12);
      header[0] = 0x80;
      header[1] = 120 | (index === 0 ? 0x80 : 0);
      header.writeUInt16BE((30_000 + index) & 0xffff, 2);
      header.writeUInt32BE((index * 960) >>> 0, 4);
      header.writeUInt32BE(ssrc, 8);
      if (Number(wants[String(ssrc)] ?? wants.any ?? 100) > 0) {
        udp.send(sealRtp(Buffer.concat([header, voiceTone[index % voiceTone.length]!]), key, counter++, 12), peer.port, peer.address);
      }
    }
    index++;
  }, 20);
  speakerTimers.push(timer);
  return true;
}
