// The fake Discord's checks of AV1's RTP framing (the AV1 RTP payload
// specification): aggregation elements and the OBUs in them.
// testing/fake_discord.ts uses them on each AV1 packet a stream sends.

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
export function av1ObuValid(obu: Buffer): boolean {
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
