// What the seeded history is written from: sample text, the load generators' state and the DMs' start.
import { args } from "../base/config.ts";
import type { User } from "../base/users.ts";
import { HISTORY_START } from "../base/ids.ts";

export function sample(index: number): string {
  switch (index % 4) {
    case 0:
      return `Message ${index}: short one`;
    case 1:
      return `Message ${index}: a longer line about the plan for the weekend, so it wraps across the timeline at ordinary window widths`;
    case 2:
      return `Message ${index} with **bold**, \`code\` and a list:\n- one\n- two`;
    default:
      return `Message ${index}: 👍 sounds good`;
  }
}

export const extra = Number(args.extra);

export const cdnDelay = Number(args["cdn-delay"]);

export const imageEvery = Number(args.images);

/** With `--name-styles`, each writer wears the next of Discord's display name
 *  effects in the next of its fonts, named after them. */
export function nameStyleSample(n: number): Pick<User, "global_name" | "style"> {
  const effects = ["solid", "gradient", "neon", "toon", "pop", "glow", "prism", "gummy"];
  const fonts = [3, 4, 6, 8, 12, 13, 14, 15, 16, 11];
  const palettes = [[0xff7eb3], [0xff7eb3, 0x7a5cff], [0x00ff99], [0xffaa33], [0x3388ff], [0xff5555, 0xffdd55], [0x66ccff, 0xff66cc, 0xffee66], [0x101010, 0x55aa77]];
  const effect = n % effects.length;
  return {
    global_name: `${effects[effect]} name ${n}`,
    style: { font: fonts[n % fonts.length]!, effect: effect + 1, colors: palettes[effect]! },
  };
}

export const ROOM_HISTORY = 60;

export let crowd: ReturnType<typeof setInterval> | undefined;
export function setCrowd<T extends typeof crowd>(value: T): T {
  crowd = value;
  return value;
}

export let churn: ReturnType<typeof setInterval> | undefined;
export function setChurn<T extends typeof churn>(value: T): T {
  churn = value;
  return value;
}

export let crowdCount = 0;
export function setCrowdCount<T extends typeof crowdCount>(value: T): T {
  crowdCount = value;
  return value;
}

export let burst: ReturnType<typeof setInterval> | undefined;
export function setBurst<T extends typeof burst>(value: T): T {
  burst = value;
  return value;
}

export let burstPosted = 0;
export function setBurstPosted<T extends typeof burstPosted>(value: T): T {
  burstPosted = value;
  return value;
}

export let burstTotal = 0;
export function setBurstTotal<T extends typeof burstTotal>(value: T): T {
  burstTotal = value;
  return value;
}

/** The pictures bursts attach, drawn once: 960x640 PNGs. */
export let burstPictures: Uint8Array[] | undefined;
export function setBurstPictures<T extends typeof burstPictures>(value: T): T {
  burstPictures = value;
  return value;
}

export const DM_START = HISTORY_START + 86_400_000;
