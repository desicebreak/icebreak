// Generated PNG, APNG and GIF pictures.
import { deflateSync } from "node:zlib";

// --- Files ------------------------------------------------------------------

const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});

export function crc32(bytes: Uint8Array): number {
  let c = 0xffffffff;
  for (const byte of bytes) c = crcTable[(c ^ byte) & 0xff]! ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type: string, data: Uint8Array): Uint8Array {
  const out = new Uint8Array(12 + data.length);
  const view = new DataView(out.buffer);
  view.setUint32(0, data.length);
  out.set(new TextEncoder().encode(type), 4);
  out.set(data, 8);
  view.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)));
  return out;
}

/** The Matrix fixture's sunset.png gradient, drawn at any size. */
export function sunset(width: number, height: number): Uint8Array {
  return png(width, height, (x, y) => {
    const sx = Math.floor((x * 800) / width);
    const sy = Math.floor((y * 500) / height);
    return [Math.floor(sx / 4) & 255, Math.floor(sy / 3) & 255, 160, 255];
  });
}

/** An avatar or server icon: two tones split diagonally, picked from its path. */
// Banners are wide, as Discord's are.
export function picture(path: string, side = 128): Uint8Array {
  const hue = crc32(new TextEncoder().encode(path));
  const light = [(hue >>> 16) & 255, (hue >>> 8) & 255, hue & 255].map((c) => 96 + (c % 160));
  const dark = light.map((c) => c >> 1);
  const [width, height] = /\/(banners|splashes)\//.test(path) ? [600, 240] : [side, side];
  return png(width, height, (x, y) => [...(x / width + y / height < 1 ? light : dark), 255]);
}

export function png(width: number, height: number, pixel: (x: number, y: number) => number[]): Uint8Array {
  const raw = new Uint8Array((width * 4 + 1) * height);
  for (let y = 0; y < height; y++) {
    const row = y * (width * 4 + 1);
    for (let x = 0; x < width; x++) raw.set(pixel(x, y), row + 1 + x * 4);
  }
  const header = new Uint8Array(13);
  const view = new DataView(header.buffer);
  view.setUint32(0, width);
  view.setUint32(4, height);
  header.set([8, 6, 0, 0, 0], 8);
  const parts = [
    new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", new Uint8Array()),
  ];
  return new Uint8Array(Buffer.concat(parts));
}

/** Five discs, three over two, where a badge pack has its badges. */
export function badgePack(path: string): Uint8Array {
  const hue = crc32(new TextEncoder().encode(path));
  const centers = [[124, 142], [300, 142], [476, 142], [210, 304], [386, 304]];
  return png(600, 440, (x, y) => {
    const at = centers.findIndex(([cx, cy]) => Math.hypot(x - cx!, y - cy!) < 62);
    if (at < 0) return [0, 0, 0, 0];
    const shade = (shift: number) => 90 + (((hue >>> shift) + at * 47) % 160);
    return [shade(0), shade(8), shade(16), 255];
  });
}

/** A tag's badge: a disc of its primary colour in a ring of its secondary. */
export function tagBadge(primary: string, secondary: string): Uint8Array {
  const rgb = (hex: string) => [0, 2, 4].map((at) => parseInt(hex.slice(at, at + 2), 16));
  return png(32, 32, (x, y) => {
    const far = Math.hypot(x - 15.5, y - 15.5);
    return far < 10 ? [...rgb(primary), 255] : far < 15 ? [...rgb(secondary), 255] : [0, 0, 0, 0];
  });
}

/** An animated PNG that loops, showing `perSecond` of its frames a second. */
export function apng(width: number, height: number, frames: ((x: number, y: number) => number[])[], perSecond = 10): Uint8Array {
  // The first frame's data is the PNG's own IDAT; each other's goes in an fdAT
  // after its number. Numbers count the fcTL and fdAT chunks in turn.
  let sequence = 0;
  const number = (value: number) => {
    const bytes = new Uint8Array(4);
    new DataView(bytes.buffer).setUint32(0, value);
    return bytes;
  };
  const control = () => {
    const body = new Uint8Array(26);
    const view = new DataView(body.buffer);
    view.setUint32(0, sequence++);
    view.setUint32(4, width);
    view.setUint32(8, height);
    view.setUint16(20, 1);
    view.setUint16(22, perSecond);
    return chunk("fcTL", body);
  };
  const image = (pixel: (x: number, y: number) => number[]) => {
    const raw = new Uint8Array((width * 4 + 1) * height);
    for (let y = 0; y < height; y++) {
      const row = y * (width * 4 + 1);
      for (let x = 0; x < width; x++) raw.set(pixel(x, y), row + 1 + x * 4);
    }
    return deflateSync(raw);
  };
  const header = new Uint8Array(13);
  const view = new DataView(header.buffer);
  view.setUint32(0, width);
  view.setUint32(4, height);
  header.set([8, 6, 0, 0, 0], 8);
  const parts = [new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", header)];
  parts.push(chunk("acTL", new Uint8Array([...number(frames.length), ...number(0)])));
  frames.forEach((frame, index) => {
    parts.push(control());
    parts.push(index === 0
      ? chunk("IDAT", image(frame))
      : chunk("fdAT", new Uint8Array([...number(sequence++), ...image(frame)])));
  });
  parts.push(chunk("IEND", new Uint8Array()));
  return new Uint8Array(Buffer.concat(parts));
}

/**
 * An animated GIF that loops: each frame's pixels as indexes into `palette`,
 * each shown for `delay` hundredths of a second. Its LZW data is uncompressed:
 * literal 9-bit codes, with a clear code before the code table would grow.
 */
function gif(width: number, height: number, palette: number[][], frames: Uint8Array[], delay: number): Uint8Array {
  const bytes: number[] = [];
  const word = (n: number) => bytes.push(n & 255, (n >> 8) & 255);
  bytes.push(...new TextEncoder().encode("GIF89a"));
  word(width);
  word(height);
  bytes.push(0xf7, 0, 0);
  for (let i = 0; i < 256; i++) bytes.push(...(palette[i] ?? [0, 0, 0]));
  bytes.push(0x21, 0xff, 11, ...new TextEncoder().encode("NETSCAPE2.0"), 3, 1, 0, 0, 0);
  for (const frame of frames) {
    bytes.push(0x21, 0xf9, 4, 0, delay & 255, delay >> 8, 0, 0);
    bytes.push(0x2c);
    word(0);
    word(0);
    word(width);
    word(height);
    bytes.push(0, 8);
    const codes: number[] = [];
    frame.forEach((pixel, index) => {
      if (index % 250 === 0) codes.push(256);
      codes.push(pixel);
    });
    codes.push(257);
    const packed: number[] = [];
    let bits = 0;
    let pending = 0;
    for (const code of codes) {
      pending |= code << bits;
      bits += 9;
      while (bits >= 8) {
        packed.push(pending & 255);
        pending >>= 8;
        bits -= 8;
      }
    }
    if (bits > 0) packed.push(pending & 255);
    for (let i = 0; i < packed.length; i += 255) {
      const block = packed.slice(i, i + 255);
      bytes.push(block.length, ...block);
    }
    bytes.push(0);
  }
  bytes.push(0x3b);
  return new Uint8Array(bytes);
}

/** A dot that crosses a square and comes back, in `count` frames. */
export function bouncing(side: number, count: number, color: number[]): Uint8Array {
  const frames = Array.from({ length: count }, (_, frame) => {
    const phase = frame / count;
    const center = side * (0.2 + 0.6 * (phase < 0.5 ? phase * 2 : 2 - phase * 2));
    const pixels = new Uint8Array(side * side);
    for (let y = 0; y < side; y++) {
      for (let x = 0; x < side; x++) {
        if (Math.hypot(x - center, y - side / 2) < side * 0.15) pixels[y * side + x] = 1;
      }
    }
    return pixels;
  });
  return gif(side, side, [[30, 31, 36], color], frames, 10);
}
