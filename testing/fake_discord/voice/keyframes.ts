// The fake Discord's check that a Go Live stream decodes: its packets are
// put together into frames, and the first keyframe is decoded with ffmpeg,
// as a viewer shows it. H264 comes as RFC 6184 has it (single NAL units,
// STAP-A and FU-A), H265 as RFC 7798 has it (single NAL units, AP and FU),
// and AV1 as its RTP payload format has it (OBU elements, fragmented across
// packets). receiveVideo (rtp.ts) calls it for each video packet.
import { av1RtpElements } from "./codecs.ts";

/** What it records on the stream: the keyframe's size and the colour at
 *  the middle of each quarter, clockwise from the top left; or why it
 *  didn't decode. */
export type Decoded = {
  decoded?: { width: number; height: number; quarters: number[][] };
  decodeError?: string;
};

/** A stream's frame being put together, its packets by sequence number,
 *  and whether its first keyframe went to ffmpeg. */
type Assembly = { timestamp: number; base: number; packets: Map<number, Buffer>; decoding: boolean };
const assemblies = new WeakMap<Decoded, Assembly>();

/** Puts a stream's packets together into frames and decodes its first
 *  keyframe, in H264, H265 or AV1. */
export function assembleKeyframe(
  stream: Decoded, codec: string, payload: Buffer, sequence: number, timestamp: number, marker: boolean,
) {
  let assembly = assemblies.get(stream);
  if (assembly?.decoding) return;
  if (!assembly || assembly.timestamp !== timestamp) {
    assembly = { timestamp, base: sequence, packets: new Map(), decoding: false };
    assemblies.set(stream, assembly);
  }
  assembly.packets.set(sequence, Buffer.from(payload));
  if (!marker) return;
  const base = assembly.base;
  const ordered = [...assembly.packets.entries()]
    .sort(([a], [b]) => ((a - base + 0x8000) & 0xffff) - ((b - base + 0x8000) & 0xffff))
    .map(([, packet]) => packet);
  const keyframe = codec === "H264" ? h264Keyframe(ordered)
    : codec === "H265" ? h265Keyframe(ordered)
    : codec === "AV1" ? av1Keyframe(ordered)
    : undefined;
  if (!keyframe) return;
  assembly.decoding = true;
  const format = codec === "H264" ? "h264" : codec === "H265" ? "hevc" : "obu";
  decodeKeyframe(stream, format, keyframe).catch((error) => {
    stream.decodeError = String(error);
  });
}

/** Annex B of NAL units, each after a start code. */
function annexB(units: Buffer[]): Buffer {
  return Buffer.concat(units.flatMap((unit) => [Buffer.from([0, 0, 0, 1]), unit]));
}

/** An H264 frame's NAL units in Annex B, if it has an IDR slice. */
function h264Keyframe(packets: Buffer[]): Buffer | undefined {
  const units: Buffer[] = [];
  let fragment: Buffer[] | undefined;
  for (const packet of packets) {
    const type = packet[0]! & 0x1f;
    if (type >= 1 && type <= 23) units.push(packet);
    else if (type === 24) {
      for (let at = 1; at + 2 <= packet.length; at += 2 + packet.readUInt16BE(at)) {
        units.push(packet.subarray(at + 2, at + 2 + packet.readUInt16BE(at)));
      }
    } else if (type === 28 && packet.length > 2) {
      const header = packet[1]!;
      if (header & 0x80) fragment = [Buffer.from([(packet[0]! & 0xe0) | (header & 0x1f)])];
      fragment?.push(packet.subarray(2));
      if (header & 0x40 && fragment) {
        units.push(Buffer.concat(fragment));
        fragment = undefined;
      }
    }
  }
  return units.some((unit) => (unit[0]! & 0x1f) === 5) ? annexB(units) : undefined;
}

/** An H265 frame's NAL units in Annex B, if it has an IRAP picture. */
function h265Keyframe(packets: Buffer[]): Buffer | undefined {
  const units: Buffer[] = [];
  let fragment: Buffer[] | undefined;
  for (const packet of packets) {
    if (packet.length < 3) continue;
    const type = (packet[0]! >> 1) & 0x3f;
    if (type < 48) units.push(packet);
    else if (type === 48) {
      for (let at = 2; at + 2 <= packet.length; at += 2 + packet.readUInt16BE(at)) {
        units.push(packet.subarray(at + 2, at + 2 + packet.readUInt16BE(at)));
      }
    } else if (type === 49) {
      const header = packet[2]!;
      if (header & 0x80) fragment = [Buffer.from([(packet[0]! & 0x81) | ((header & 0x3f) << 1), packet[1]!])];
      fragment?.push(packet.subarray(3));
      if (header & 0x40 && fragment) {
        units.push(Buffer.concat(fragment));
        fragment = undefined;
      }
    }
  }
  const irap = (unit: Buffer) => ((unit[0]! >> 1) & 0x3f) >= 16 && ((unit[0]! >> 1) & 0x3f) <= 21;
  return units.some(irap) ? annexB(units) : undefined;
}

/** LEB128 of `value`, as an OBU's size field. */
function leb128(value: number): Buffer {
  const bytes: number[] = [];
  do {
    let byte = value & 0x7f;
    value = Math.floor(value / 128);
    if (value) byte |= 0x80;
    bytes.push(byte);
  } while (value);
  return Buffer.from(bytes);
}

/** An AV1 temporal unit as low-overhead OBUs after a temporal delimiter,
 *  each with its size, if it has a sequence header. */
function av1Keyframe(packets: Buffer[]): Buffer | undefined {
  const obus: Buffer[] = [];
  let fragment: Buffer | undefined;
  for (const packet of packets) {
    const parsed = av1RtpElements(packet);
    if (!parsed) return;
    parsed.elements.forEach((element, index) => {
      let obu = index === 0 && parsed.z && fragment ? Buffer.concat([fragment, element]) : element;
      if (index === 0) fragment = undefined;
      if (index === parsed.elements.length - 1 && parsed.y) {
        fragment = obu;
        return;
      }
      obus.push(obu);
    });
  }
  const sized = obus.map((obu) => {
    if (obu[0]! & 0x02) return obu;
    const header = obu.subarray(0, obu[0]! & 0x04 ? 2 : 1);
    const rest = obu.subarray(header.length);
    return Buffer.concat([Buffer.from([header[0]! | 0x02]), header.subarray(1), leb128(rest.length), rest]);
  });
  const type = (obu: Buffer) => (obu[0]! >> 3) & 0x0f;
  if (!sized.some((obu) => type(obu) === 1)) return;
  return Buffer.concat([Buffer.from([0x12, 0]), ...sized.filter((obu) => type(obu) !== 2)]);
}

/** Decodes one keyframe in `format` with ffmpeg into a PPM, as a viewer
 *  would show it, and keeps its size and the colours of its quarters. */
async function decodeKeyframe(stream: Decoded, format: string, bytes: Buffer) {
  const ffmpeg = Bun.spawn(
    ["ffmpeg", "-v", "error", "-f", format, "-i", "pipe:0", "-frames:v", "1", "-f", "image2pipe", "-c:v", "ppm", "pipe:1"],
    { stdin: bytes, stdout: "pipe", stderr: "pipe" },
  );
  const [ppm, errors, status] = await Promise.all([
    new Response(ffmpeg.stdout).arrayBuffer(),
    new Response(ffmpeg.stderr).text(),
    ffmpeg.exited,
  ]);
  // P6, width, height and 255, each after whitespace, then RGB bytes.
  const header = /^P6\s+(\d+)\s+(\d+)\s+255\s/.exec(new TextDecoder().decode(new Uint8Array(ppm, 0, Math.min(ppm.byteLength, 32))));
  if (status !== 0 || !header) {
    stream.decodeError = errors.trim() || `ffmpeg exited with ${status}`;
    return;
  }
  const [width, height] = [Number(header[1]), Number(header[2])];
  const pixels = new Uint8Array(ppm, header[0].length);
  const at = (x: number, y: number) => [...pixels.subarray((y * width + x) * 3, (y * width + x) * 3 + 3)];
  const [left, right, top, bottom] = [width >> 2, (width * 3) >> 2, height >> 2, (height * 3) >> 2];
  stream.decoded = { width, height, quarters: [at(left, top), at(right, top), at(right, bottom), at(left, bottom)] };
}
