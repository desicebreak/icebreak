// The games "Server"'s members play and those its profile may list, by
// application id. Each is in the detectable list too, which is where
// Icebreak finds games by name, but with a Steam id and no program.
import { FACTORIO } from "./presence.ts";

const NAMES = [
  "Minecraft", "Deep Rock Galactic", "Stardew Valley", "Terraria", "Hollow Knight", "Balatro", "Portal 2",
  "Celeste", "Hades", "Valheim", "Subnautica", "Outer Wilds", "Slay the Spire", "Dead Cells", "RimWorld",
  "Satisfactory", "Half-Life 2", "Cuphead", "Undertale",
];

type Game = { id: string; name: string; icon_hash: string | null; cover_image_hash: string | null };

export const games: Game[] = [
  { id: FACTORIO, name: "Factorio", icon_hash: "factorioicon", cover_image_hash: "factoriocover" },
  ...NAMES.map((name, at) => ({
    id: String(1400000000000000901n + BigInt(at)),
    name,
    icon_hash: `gameicon${at}`,
    // One with no cover, which shows its icon.
    cover_image_hash: at === 4 ? null : `gamecover${at}`,
  })),
  // Found by name only: no member plays it.
  { id: "1400000000000000990", name: "Mini Metro", icon_hash: null, cover_image_hash: null },
];

/** Games only GET /games/autocomplete finds: Discord knows more than it detects. */
const undetected: Game[] = [
  { id: "1400000000000000991", name: "Mini Kart Cup", icon_hash: "gameiconkart", cover_image_hash: "gamecoverkart" },
];
export const allGames = [...games, ...undetected];

/** A game as GET /games/autocomplete gives it, in the shape Discord's web
 *  client reads: docs.discord.food doesn't have the route. */
export function foundGame({ id, name, icon_hash }: Game) {
  return { id, name, icon: icon_hash && { type: "hash", value: icon_hash }, platform_availability: [] };
}

/** What the members play most, as GET /guilds/{id}/top-games has it: 20 at most. */
export const topGames = games.slice(0, 20).map((game, at) => ({
  game_application_id: game.id,
  activity_level: at < 5 ? 3 : 1,
  activity_score: 1000 - at * 40,
}));

/** A game as GET /games and the detectable list give it. */
export function wireGame({ id, name, icon_hash, cover_image_hash }: Game) {
  return {
    id, name, icon_hash, cover_image_hash,
    aliases: [], executables: [], themes: [], hook: true, overlay: false, overlay_methods: null,
    overlay_warn: false, overlay_compatibility_hook: false, companies: [],
  };
}

/** The games as the CDN's detectable list has them. */
export const detectable = games.map((game, at) => ({
  ...wireGame(game), third_party_skus: [{ distributor: "steam", id: String(900_000 + at), sku: String(900_000 + at) }],
}));
