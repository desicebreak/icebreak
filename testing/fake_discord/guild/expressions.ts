// Custom emoji and stickers, and Discord's sticker packs.
import {
  EMOJI_PARTY,
  EMOJI_TALK,
  GUILD,
  STICKER_BOUNCE,
  STICKER_LOTTIE,
  STICKER_PARTY,
  STICKER_PUFF,
  STICKER_WAVE,
  STICKER_WUMPUS,
} from "../base/config.ts";
import { users } from "../base/users.ts";
import { wireUser } from "../base/looks.ts";
import { serverSettings } from "./guild.ts";

// "Server"'s emoji and stickers, with who uploaded each: Bob's :talk: and
// :party: to begin with, and the pictures of those uploaded since.
export type ServerEmoji = { id: string; name: string; animated: boolean; user: string };

export type ServerSticker = { id: string; name: string; tags: string; description: string; format_type: number; user: string };

export const SERVER_EMOJIS = (): ServerEmoji[] => [
  { id: EMOJI_TALK, name: "talk", animated: false, user: users.bob.id },
  { id: EMOJI_PARTY, name: "party", animated: true, user: users.bob.id },
];

/** "Server"'s own stickers, as its members' picker lists them. */
export const SERVER_STICKERS = (): ServerSticker[] => [
  { id: STICKER_WAVE, name: "Wave", tags: "👋", description: "", format_type: 1, user: users.bob.id },
  { id: STICKER_BOUNCE, name: "Bounce", tags: "🏀", description: "", format_type: 4, user: users.bob.id },
  { id: STICKER_LOTTIE, name: "Lottie", tags: "✨", description: "", format_type: 3, user: users.bob.id },
];

export const expressions = {
  emojis: SERVER_EMOJIS(),
  stickers: SERVER_STICKERS(),
  made: 0,
  pictures: new Map<string, { type: string; data: Uint8Array }>(),
};

/** The servers whose most used emoji were asked for, in order. */
export const topEmojiAsks: string[] = [];

export function isAnimatedEmoji(id: string | null): boolean {
  return id !== null && expressions.emojis.some((emoji) => emoji.id === id && emoji.animated);
}

// Discord's default sticker packs, as GET /sticker-packs lists them: PNG, GIF
// and Lottie stickers, all served from the CDN like the server's own.
export const STICKER_PACKS = {
  sticker_packs: [
    {
      id: "1400000000000000400", name: "Wumpus", description: "Wumpus everywhere", sku_id: "1400000000000000500",
      cover_sticker_id: STICKER_WUMPUS, banner_asset_id: null,
      stickers: [
        { id: STICKER_WUMPUS, name: "Wumpus Wave", tags: "wave", description: null, type: 1, format_type: 1, available: true },
        { id: STICKER_PARTY, name: "Wumpus Party", tags: "party", description: null, type: 1, format_type: 4, available: true },
      ],
    },
    {
      id: "1400000000000000401", name: "Animated", description: "The ones that move", sku_id: "1400000000000000501",
      cover_sticker_id: STICKER_PUFF, banner_asset_id: null,
      stickers: [
        { id: STICKER_PUFF, name: "Puff", tags: "puff", description: null, type: 1, format_type: 3, available: true },
      ],
    },
  ],
};

/** A sticker's id, name and format, by id: a server's own or a default pack's. */
export function stickerById(id: string): { id: string; name: string; format_type: number } | undefined {
  const own = expressions.stickers.find((sticker) => sticker.id === id);
  if (own) return { id: own.id, name: own.name, format_type: own.format_type };
  for (const pack of STICKER_PACKS.sticker_packs) {
    const found = pack.stickers.find((sticker) => sticker.id === id);
    if (found) return found;
  }
  return undefined;
}

export function wireEmoji(emoji: ServerEmoji, uploader = false) {
  const user = Object.values(users).find((known) => known.id === emoji.user);
  return {
    id: emoji.id, name: emoji.name, animated: emoji.animated, available: true, managed: false, require_colons: true, roles: [],
    ...(uploader && user ? { user: wireUser(user) } : {}),
  };
}

export function wireSticker(sticker: ServerSticker, uploader = false) {
  const user = Object.values(users).find((known) => known.id === sticker.user);
  return {
    id: sticker.id, name: sticker.name, tags: sticker.tags, description: sticker.description || null,
    type: 2, format_type: sticker.format_type, available: true, guild_id: GUILD,
    ...(uploader && user ? { user: wireUser(user) } : {}),
  };
}

/** Each kind of emoji's slots, as Discord's client counts them. */
export function emojiSlots(): number {
  return Math.max(serverSettings.features.includes("MORE_EMOJI") ? 200 : 50, 50 + extraEmojiSlots());
}

export function extraEmojiSlots(): number {
  return [0, 50, 100, 200][Math.min(serverSettings.premium_tier, 3)]!;
}

export function stickerSlots(): number {
  if (serverSettings.features.includes("MORE_STICKERS")) return 120;
  return [5, 15, 30, 60][Math.min(serverSettings.premium_tier, 3)]!;
}
