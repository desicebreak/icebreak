// The fake Discord's check that a Go Live stream's H264 decodes: its
// packets are put together into frames (RFC 6184: single NAL units, STAP-A
// and FU-A), and the first keyframe is decoded with ffmpeg, as a viewer
// shows it. receiveVideo (rtp.ts) calls it for each H264 packet.

/** What it records on the stream: the keyframe's size and the colour at
 *  the middle of each quarter, clockwise from the top left; or why it
 *  didn't decode. */
export type Decoded = {
  decoded?: { width: number; height: number; quarters: number[][] };
  decodeError?: string;
};

/** A stream's H264 frame being put together, its packets by sequence
 *  number, and whether its first keyframe went to ffmpeg. */
type H264Assembly = { timestamp: number; base: number; packets: Map<number, Buffer>; decoding: boolean };
const h264Assembly = new WeakMap<Decoded, H264Assembly>();

/** Puts H264 packets together into frames (RFC 6184: single NAL units,
 *  STAP-A and FU-A) and decodes the first keyframe. */
export function assembleH264(stream: Decoded, payload: Buffer, sequence: number, timestamp: number, marker: boolean) {
  let assembly = h264Assembly.get(stream);
  if (assembly?.decoding) return;
  if (!assembly || assembly.timestamp !== timestamp) {
    assembly = { timestamp, base: sequence, packets: new Map(), decoding: false };
    h264Assembly.set(stream, assembly);
  }
  assembly.packets.set(sequence, Buffer.from(payload));
  if (!marker) return;
  const base = assembly.base;
  const ordered = [...assembly.packets.entries()]
    .sort(([a], [b]) => ((a - base + 0x8000) & 0xffff) - ((b - base + 0x8000) & 0xffff))
    .map(([, packet]) => packet);
  const units: Buffer[] = [];
  let fragment: Buffer[] | undefined;
  for (const packet of ordered) {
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
  if (!units.some((unit) => (unit[0]! & 0x1f) === 5)) return;
  assembly.decoding = true;
  const annexB = Buffer.concat(units.flatMap((unit) => [Buffer.from([0, 0, 0, 1]), unit]));
  decodeKeyframe(stream, annexB).catch((error) => {
    stream.decodeError = String(error);
  });
}

/** Decodes one H264 keyframe with ffmpeg into a PPM, as a viewer would
 *  show it, and keeps its size and the colours of its quarters. */
async function decodeKeyframe(stream: Decoded, annexB: Buffer) {
  const ffmpeg = Bun.spawn(
    ["ffmpeg", "-v", "error", "-f", "h264", "-i", "pipe:0", "-frames:v", "1", "-f", "image2pipe", "-c:v", "ppm", "pipe:1"],
    { stdin: annexB, stdout: "pipe", stderr: "pipe" },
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
