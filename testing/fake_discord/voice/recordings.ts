// Recorded video and audio the voice server sends.
import { readFileSync } from "node:fs";
import { fixtures } from "../base/config.ts";
import { oggPackets, type Recorded } from "./voice_types.ts";

/** VP8 frames from an IVF file: a 32-byte header, then sized frames; or
 *  VP9's, with `vp9`, whose profile 0 keyframes clear bit 2 of their
 *  first byte (frame_type). */
export function ivf(file: Buffer, vp9 = false): Recorded {
  const frames: Recorded = [];
  for (let at = file.readUInt16LE(6); at + 12 <= file.length; ) {
    const size = file.readUInt32LE(at);
    const data = file.subarray(at + 12, at + 12 + size);
    frames.push({ data, keyframe: (data[0]! & (vp9 ? 0x04 : 1)) === 0 });
    at += 12 + size;
  }
  return frames;
}

/** H264 access units from an Annex B stream with access unit delimiters,
 *  as lists of NAL units; or H265's, with `hevc`. */
export function annexB(file: Buffer, hevc = false): { units: Buffer[]; keyframe: boolean }[] {
  const starts: number[] = [];
  for (let at = 0; at + 3 <= file.length; at++) {
    if (file[at] === 0 && file[at + 1] === 0 && file[at + 2] === 1) starts.push(at + 3);
  }
  const units = starts.map((start, index) => {
    let end = index + 1 < starts.length ? starts[index + 1]! - 3 : file.length;
    if (file[end - 1] === 0) end--;
    return file.subarray(start, end);
  });
  const frames: { units: Buffer[]; keyframe: boolean }[] = [];
  // H264's delimiter is type 9 and its IDR slice 5; H265's delimiter is
  // type 35, and types 16 to 21 start a picture anew.
  const [delimiter, isKey] = hevc
    ? [35, (type: number) => type >= 16 && type <= 21]
    : [9, (type: number) => type === 5];
  for (const unit of units) {
    const type = hevc ? (unit[0]! >> 1) & 0x3f : unit[0]! & 0x1f;
    if (type === delimiter || frames.length === 0) frames.push({ units: [], keyframe: false });
    if (type === delimiter) continue;
    frames.at(-1)!.units.push(unit);
    if (isKey(type)) frames.at(-1)!.keyframe = true;
  }
  return frames.filter((frame) => frame.units.length > 0);
}

/** An AV1 recording's temporal units as OBU elements, each OBU without
 *  its size field, temporal delimiters left out; a unit with a sequence
 *  header (type 1) is a keyframe. */
export function obus(file: Buffer): { elements: Buffer[]; keyframe: boolean }[] {
  const frames: { elements: Buffer[]; keyframe: boolean }[] = [];
  for (let at = 0; at < file.length; ) {
    const header = file[at]!;
    const extension = header & 0x04 ? 1 : 0;
    let size = 0;
    let read = at + 1 + extension;
    for (let shift = 0; ; shift += 7) {
      const byte = file[read++]!;
      size += (byte & 0x7f) * 2 ** shift;
      if (!(byte & 0x80)) break;
    }
    const type = (header >> 3) & 0x0f;
    if (type === 2 || frames.length === 0) frames.push({ elements: [], keyframe: false });
    if (type !== 2) {
      const headers = Buffer.from(file.subarray(at, at + 1 + extension));
      headers[0] = header & ~0x02;
      frames.at(-1)!.elements.push(Buffer.concat([headers, file.subarray(read, read + size)]));
      if (type === 1) frames.at(-1)!.keyframe = true;
    }
    at = read + size;
  }
  return frames.filter((frame) => frame.elements.length > 0);
}

export const voiceTone = oggPackets(readFileSync(new URL("voice-tone.ogg", fixtures)));
