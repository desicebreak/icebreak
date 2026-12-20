// Favourites, frecency and the protobuf settings they live in.
import { EMOJI_TALK, GENERAL, WEEKEND } from "../base/config.ts";
import { protoBytes, text } from "../base/settings.ts";
import { SOUND_APPLAUSE } from "../voice/soundboard.ts";
import { envFavorites, linkedGif } from "./gifs.ts";

// Alice's second settings, FrecencyUserSettings: her favourite GIFs, two
// added on another client: one by its page, whose picture is a .gif, and one
// by a direct link to its file, an animated WebP, and her favourite sounds.
// PATCH replaces them.
function protoNumber(field: number, value: number): Uint8Array {
  const out = [field << 3];
  for (; ; value >>= 7) {
    if (value < 0x80) { out.push(value); break; }
    out.push(value & 0x7f | 0x80);
  }
  return new Uint8Array(out);
}

export function favoriteGifs(origin: string): string {
  const entry = (url: string, src: string, width: number, height: number, order: number) => {
    const gif = new Uint8Array([...protoNumber(1, 1), ...protoBytes(2, text(src)),
      ...protoNumber(3, width), ...protoNumber(4, height), ...protoNumber(5, order)]);
    return protoBytes(1, new Uint8Array([...protoBytes(1, text(url)), ...protoBytes(2, gif)]));
  };
  const gifs = envFavorites
    ? new Uint8Array(envFavorites.flatMap((gif, i) => [
      ...entry(gif.url, `${origin}/_favorites/${i}.${gif.extension}`, gif.media.width!, gif.media.height!, envFavorites.length - i),
    ]))
    : new Uint8Array([
      ...entry("https://klipy.com/gifs/hello-9000", `${origin}/_gifs/hello.gif`, 220, 165, 1),
      ...entry(linkedGif("wave", "webp"), `${origin}/_gifs/wave.webp`, 220, 165, 2),
    ]);
  return Buffer.from(new Uint8Array([...protoBytes(2, gifs), ...emojisUsed(), ...placesUsed(), ...favoriteSounds()])).toString("base64");
}

// Alice's favorite_emojis and emoji_frecency, as every client of hers keeps
// them, a custom emoji by its id and a Unicode one by its Discord name: her
// favourites are :talk: and the skull and crossbones, and she uses the
// crying-laughing face most, today, then a medium-dark thumbs up, and reacts
// with fire and :100:, which is a Unicode emoji's name, not an id.
function emojisUsed(): Uint8Array {
  const varint = (value: bigint) => {
    const out: number[] = [];
    for (; value >= 0x80n; value >>= 7n) out.push(Number(value & 0x7fn) | 0x80);
    out.push(Number(value));
    return out;
  };
  const used = (name: string, total: number, ago: number[]) => {
    const recent = ago.flatMap((ms) => varint(BigInt(Date.now() - ms)));
    const item = new Uint8Array([...protoNumber(1, total), ...protoBytes(2, new Uint8Array(recent))]);
    return protoBytes(1, new Uint8Array([...protoBytes(1, text(name)), ...protoBytes(2, item)]));
  };
  return new Uint8Array([
    ...protoBytes(5, new Uint8Array([...protoBytes(1, text(EMOJI_TALK)), ...protoBytes(1, text("skull_crossbones"))])),
    ...protoBytes(6, new Uint8Array([
      ...used("joy", 9, [3_600_000, 600_000]),
      ...used("thumbsup_tone4", 4, [2 * 86_400_000]),
    ])),
    ...protoBytes(13, new Uint8Array([
      ...used("fire", 5, [600_000]),
      ...used("100", 2, [86_400_000]),
    ])),
  ]);
}

// Alice's favourite sounds, favorite_soundboard_sounds: the applause, then
// the airhorn, in the order the picker shows them.
function favoriteSounds(): Uint8Array {
  const ids = [SOUND_APPLAUSE, "2"];
  const packed = new Uint8Array(ids.length * 8);
  ids.forEach((id, i) => new DataView(packed.buffer).setBigUint64(i * 8, BigInt(id), true));
  return protoBytes(8, new Uint8Array([...protoBytes(1, packed), ...protoBytes(2, packed)]));
}

// Alice's guild_and_channel_frecency, which ranks where the Forward To
// dialog lists places: Weekend plans used most, today, and #general a few
// days ago.
function placesUsed(): Uint8Array {
  const varint = (value: bigint) => {
    const out: number[] = [];
    for (; value >= 0x80n; value >>= 7n) out.push(Number(value & 0x7fn) | 0x80);
    out.push(Number(value));
    return out;
  };
  const day = 86_400_000;
  const place = (id: string, total: number, ago: number[]) => {
    const key = new Uint8Array(8);
    new DataView(key.buffer).setBigUint64(0, BigInt(id), true);
    const recent = ago.flatMap((ms) => varint(BigInt(Date.now() - ms)));
    const item = new Uint8Array([...protoNumber(1, total), ...protoBytes(2, new Uint8Array(recent))]);
    return protoBytes(1, new Uint8Array([(1 << 3) | 1, ...key, ...protoBytes(2, item)]));
  };
  return protoBytes(12, new Uint8Array([
    ...place(WEEKEND, 12, [3 * day, 2 * 3_600_000, 600_000]),
    ...place(GENERAL, 3, [4 * day, 3 * day]),
  ]));
}

export let frecencySettings: string | null = null;
export function setFrecencySettings<T extends typeof frecencySettings>(value: T): T {
  frecencySettings = value;
  return value;
}

/** A protobuf's top-level fields, each its number and its bytes as written. */
function writtenFields(bytes: Uint8Array): { number: number; bytes: Uint8Array }[] {
  const fields: { number: number; bytes: Uint8Array }[] = [];
  let at = 0;
  const varint = () => {
    let value = 0n;
    for (let shift = 0n; ; shift += 7n) {
      const byte = bytes[at++]!;
      value |= BigInt(byte & 0x7f) << shift;
      if (byte < 0x80) return value;
    }
  };
  while (at < bytes.length) {
    const start = at;
    const tag = Number(varint());
    switch (tag & 7) {
      case 0: varint(); break;
      case 1: at += 8; break;
      // The length first: `at += …` would read `at` before it moved past it.
      case 2: { const length = Number(varint()); at += length; break; }
      case 5: at += 4; break;
      default: throw new Error(`wire type ${tag & 7}`);
    }
    fields.push({ number: tag >> 3, bytes: bytes.slice(start, at) });
  }
  return fields;
}

/** `kept` with each top-level field `patch` has replaced by the patch's. */
export function mergeProto(kept: string, patch: string): string {
  const patched = writtenFields(Buffer.from(patch, "base64"));
  const replaced = new Set(patched.map((field) => field.number));
  const merged = [...writtenFields(Buffer.from(kept, "base64")).filter((field) => !replaced.has(field.number)), ...patched];
  return Buffer.concat(merged.map((field) => field.bytes)).toString("base64");
}
