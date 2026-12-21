// Reading keyframes and sizes out of VP8, H.264, H.265 and AV1.
import { av1Validation, type Received } from "./voice_types.ts";

/** Reads one unsigned LEB128 value and returns its value and next byte. */
function av1Leb128(bytes: Buffer, at: number): [number, number] | undefined {
  let value = 0;
  let shift = 0;
  for (let index = 0; index < 8 && at < bytes.length; index++, shift += 7) {
    const byte = bytes[at++]!;
    const part = (byte & 0x7f) * 2 ** shift;
    if (value > Number.MAX_SAFE_INTEGER - part) return;
    value += part;
    if (!(byte & 0x80)) return [value, at];
  }
}

/** Parses AV1 RTP aggregation elements, including length-prefixed fragments. */
export function av1RtpElements(payload: Buffer): {
  z: boolean; y: boolean; n: boolean; elements: Buffer[];
} | undefined {
  if (payload.length < 2 || (payload[0]! & 0x07)) return;
  const aggregation = payload[0]!;
  const z = Boolean(aggregation & 0x80);
  const y = Boolean(aggregation & 0x40);
  const w = (aggregation >> 4) & 0x03;
  const n = Boolean(aggregation & 0x08);
  if (z && n) return;
  const elements: Buffer[] = [];
  let at = 1;
  if (w === 0) {
    while (at < payload.length) {
      const length = av1Leb128(payload, at);
      if (!length || length[0] === 0 || length[0] > payload.length - length[1]) return;
      const end = length[1] + length[0];
      elements.push(payload.subarray(length[1], end));
      at = end;
    }
  } else {
    for (let index = 0; index < w; index++) {
      let size: number;
      if (index === w - 1) {
        size = payload.length - at;
      } else {
        const length = av1Leb128(payload, at);
        if (!length || length[0] === 0 || length[0] > payload.length - length[1]) return;
        size = length[0];
        at = length[1];
      }
      if (size === 0 || size > payload.length - at) return;
      elements.push(payload.subarray(at, at + size));
      at += size;
    }
    if (at !== payload.length) return;
  }
  return elements.length ? { z, y, n, elements } : undefined;
}

/** Checks an unfragmented AV1 OBU, including header and optional size field. */
function av1ObuValid(obu: Buffer): boolean {
  if (!obu.length) return false;
  const header = obu[0]!;
  const type = (header >> 3) & 0x0f;
  if ((header & 0x81) || type === 0 || type === 2 || type === 8 || (type >= 9 && type <= 14))
    return false;
  let at = 1;
  if (header & 0x04) {
    if (at >= obu.length || (obu[at]! & 0x07)) return false;
    at++;
  }
  if (header & 0x02) {
    const size = av1Leb128(obu, at);
    if (!size || size[0] !== obu.length - size[1]) return false;
  }
  return true;
}

/** Checks OBU fragments across RTP packets and validates temporal-unit markers. */
export function validateAv1Payload(
  stream: Received, payload: Buffer, timestamp: number, marker: boolean,
): { valid: boolean; completedObus: number } {
  const parsed = av1RtpElements(payload);
  const previous = av1Validation.get(stream) ?? {};
  let fragment = previous.fragment;
  let invalid = !parsed
    || (parsed.n && parsed.z)
    || (marker && parsed.y)
    || (previous.timestamp !== undefined && previous.timestamp !== timestamp)
    || Boolean(fragment) !== Boolean(parsed?.z)
    || (parsed?.n && previous.timestamp !== undefined);
  let completedObus = 0;
  if (!invalid && parsed) {
    for (let index = 0; index < parsed.elements.length; index++) {
      const first = index === 0;
      const last = index === parsed.elements.length - 1;
      let obu = parsed.elements[index]!;
      const continuing = first && parsed.z;
      if (continuing) {
        obu = Buffer.concat([fragment!, obu]);
        fragment = undefined;
      } else if (first && fragment) {
        invalid = true;
        break;
      }
      if (last && parsed.y) {
        fragment = obu;
        continue;
      }
      if (!av1ObuValid(obu)) {
        invalid = true;
        break;
      }
      completedObus++;
    }
  }
  if (marker && fragment) invalid = true;
  if (invalid) {
    av1Validation.set(stream, {});
    return { valid: false, completedObus: 0 };
  }
  av1Validation.set(stream, marker ? {} : {
    timestamp,
    ...(fragment ? { fragment } : {}),
  });
  return { valid: true, completedObus };
}

/** The size a VP8 keyframe's first packet gives. */
export function vp8Keyframe(payload: Buffer): [number, number] | undefined {
  let at = 0;
  const descriptor = payload[at++]!;
  if (descriptor & 0x80) {
    const extended = payload[at++]!;
    if (extended & 0x80) at += payload[at]! & 0x80 ? 2 : 1;
    if (extended & 0x40) at++;
    if (extended & 0x30) at++;
  }
  const frame = payload.subarray(at);
  const start = descriptor & 0x10 && (descriptor & 0x07) === 0;
  if (start && (frame[0]! & 1) === 0 && frame[3] === 0x9d && frame[4] === 0x01 && frame[5] === 0x2a)
    return [frame.readUInt16LE(6) & 0x3fff, frame.readUInt16LE(8) & 0x3fff];
}

/** The size an H265 packet's sequence parameter set (type 33) gives: whole,
 * or in an aggregation packet (type 48). */
export function h265Keyframe(payload: Buffer): [number, number] | undefined {
  const type = (payload[0]! >> 1) & 0x3f;
  if (type === 33) return h265SpsSize(payload);
  if (type !== 48) return undefined;
  for (let at = 2; at + 2 <= payload.length; at += 2 + payload.readUInt16BE(at)) {
    const unit = payload.subarray(at + 2, at + 2 + payload.readUInt16BE(at));
    if (((unit[0]! >> 1) & 0x3f) === 33) return h265SpsSize(unit);
  }
}

/** Reads the picture size from an H265 SPS (H.265 7.3.2.2.1), less its
 * conformance window: 4:2:0 encoders code 1080 lines as 1088 and crop 8. */
function h265SpsSize(nal: Buffer): [number, number] | undefined {
  const bytes: number[] = [];
  for (let i = 2; i < nal.length; i++) {
    if (bytes.length >= 2 && nal[i] === 3 && bytes.at(-1) === 0 && bytes.at(-2) === 0) continue;
    bytes.push(nal[i]!);
  }
  let bit = 0;
  const read = (count: number) => {
    let value = 0;
    for (let i = 0; i < count; i++, bit++) value = value * 2 + ((bytes[bit >> 3]! >> (7 - (bit & 7))) & 1);
    return value;
  };
  const golomb = () => {
    let zeros = 0;
    while (read(1) === 0 && zeros < 32) zeros++;
    return 2 ** zeros - 1 + read(zeros);
  };
  read(4); // sps_video_parameter_set_id
  const subLayers = read(3); // sps_max_sub_layers_minus1
  read(1);
  // profile_tier_level: profile, compatibility flags, constraints, level.
  read(8); read(32); read(48); read(8);
  const present: [boolean, boolean][] = [];
  for (let i = 0; i < subLayers; i++) present.push([read(1) === 1, read(1) === 1]);
  if (subLayers > 0) for (let i = subLayers; i < 8; i++) read(2);
  for (const [profile, level] of present) {
    if (profile) { read(8); read(32); read(48); }
    if (level) read(8);
  }
  golomb(); // sps_seq_parameter_set_id
  const chroma = golomb();
  if (chroma === 3) read(1);
  let width = golomb();
  let height = golomb();
  if (read(1)) {
    const [x, y] = chroma === 1 ? [2, 2] : chroma === 2 ? [2, 1] : [1, 1];
    width -= x * (golomb() + golomb());
    height -= y * (golomb() + golomb());
  }
  return [width, height];
}

/** The size an AV1 keyframe's first packet gives: N set in its aggregation
 * header, then the sequence header as its first OBU element, after its
 * length unless it's the packet's only element (W of 1). */
export function av1Keyframe(payload: Buffer): [number, number] | undefined {
  const header = payload[0]!;
  if (!(header & 0x08) || header & 0x80) return undefined;
  let at = 1;
  if (((header >> 4) & 3) !== 1) while (payload[at++]! & 0x80);
  const obu = payload[at]!;
  if (((obu >> 3) & 0x0f) !== 1) return undefined;
  return av1SequenceSize(payload.subarray(at + (obu & 0x04 ? 2 : 1)));
}

/** Reads the largest frame size from an AV1 sequence header (AV1 5.5),
 * which an encoder sets to the stream's size. */
function av1SequenceSize(bytes: Buffer): [number, number] | undefined {
  let bit = 0;
  const read = (count: number) => {
    let value = 0;
    for (let i = 0; i < count; i++, bit++) value = value * 2 + ((bytes[bit >> 3]! >> (7 - (bit & 7))) & 1);
    return value;
  };
  read(3); // seq_profile
  read(1); // still_picture
  if (read(1)) {
    read(5); // reduced_still_picture_header: seq_level_idx[0]
  } else {
    let decoderModel = false;
    let bufferDelayLength = 0;
    if (read(1)) { // timing_info_present_flag
      read(32); read(32); // num_units_in_display_tick, time_scale
      if (read(1)) { // equal_picture_interval: num_ticks_per_picture_minus_1 as uvlc
        let zeros = 0;
        while (!read(1) && zeros < 32) zeros++;
        read(zeros);
      }
      decoderModel = read(1) === 1;
      if (decoderModel) {
        bufferDelayLength = read(5) + 1;
        read(32); read(5); read(5);
      }
    }
    const initialDisplayDelay = read(1) === 1;
    const points = read(5) + 1;
    for (let i = 0; i < points; i++) {
      read(12); // operating_point_idc
      if (read(5) > 7) read(1); // seq_level_idx, seq_tier
      if (decoderModel && read(1)) read(2 * bufferDelayLength + 1);
      if (initialDisplayDelay && read(1)) read(4);
    }
  }
  const widthBits = read(4) + 1;
  const heightBits = read(4) + 1;
  return [read(widthBits) + 1, read(heightBits) + 1];
}

/** The size an H264 packet's sequence parameter set gives: whole, or first in a STAP-A. */
export function h264Keyframe(payload: Buffer): [number, number] | undefined {
  const type = payload[0]! & 0x1f;
  if (type === 7) return spsSize(payload);
  if (type === 24 && (payload[3]! & 0x1f) === 7) return spsSize(payload.subarray(3, 3 + payload.readUInt16BE(1)));
}

/** Reads the picture size from an SPS (H.264 7.3.2.1.1), as baseline encoders write it. */
function spsSize(nal: Buffer): [number, number] | undefined {
  // Undo emulation prevention: 0 0 3 stands for 0 0.
  const bytes: number[] = [];
  for (let i = 1; i < nal.length; i++) {
    if (i >= 3 && nal[i] === 3 && nal[i - 1] === 0 && nal[i - 2] === 0) continue;
    bytes.push(nal[i]!);
  }
  let bit = 0;
  const read = (count: number) => {
    let value = 0;
    for (let i = 0; i < count; i++, bit++) value = (value << 1) | ((bytes[bit >> 3]! >> (7 - (bit & 7))) & 1);
    return value;
  };
  const golomb = () => {
    let zeros = 0;
    while (read(1) === 0 && zeros < 32) zeros++;
    return (1 << zeros) - 1 + read(zeros);
  };
  const profile = read(8);
  read(16); // constraint flags and level
  golomb(); // seq_parameter_set_id
  if ([100, 110, 122, 244, 44, 83, 86, 118, 128].includes(profile)) return undefined;
  golomb(); // log2_max_frame_num_minus4
  const order = golomb();
  if (order === 0) golomb();
  else if (order === 1) return undefined;
  golomb(); // max_num_ref_frames
  read(1);
  const width = golomb() + 1;
  const height = golomb() + 1;
  const frameOnly = read(1);
  if (!frameOnly) read(1);
  read(1); // direct_8x8_inference_flag
  const crop = read(1) ? [golomb(), golomb(), golomb(), golomb()] : [0, 0, 0, 0];
  return [width * 16 - 2 * (crop[0]! + crop[1]!), (2 - frameOnly) * height * 16 - 2 * (crop[2]! + crop[3]!)];
}
