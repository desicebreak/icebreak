// Presences, applications and the detectable games.
import { users } from "../base/users.ts";

// Factorio, as Discord knows the game: Bob plays it, and its icon comes
// from GET /applications/public and the CDN's /app-icons/.
export const FACTORIO = "1400000000000000900";

// The gateway session Bob plays Factorio in, which his buttons' addresses
// are asked by, and those addresses.
export const BOB_SESSION = "b0b5e551000000000000000000fac70f";

export const FACTORIO_BUTTONS = ["https://factorio.com/", "https://mods.factorio.com/"];

export let activityMetadataReads = 0;
export function setActivityMetadataReads<T extends typeof activityMetadataReads>(value: T): T {
  activityMetadataReads = value;
  return value;
}

export const applications: Record<string, { id: string; name: string; icon: string | null }> = {
  [FACTORIO]: { id: FACTORIO, name: "Factorio", icon: "factorioicon" },
};

// Bob has played for 42 minutes when the fake starts, and Carol is 80 seconds
// into an eight-minute song, its cover on /spotify/.
export const fakeStarted = Date.now();

// Who is around and what they're doing, as their presence says.
export const presences: Record<string, { status: string; activities: unknown[]; client_status?: Record<string, string> }> = {
  [users.alice.id]: { status: "online", activities: [] },
  [users.bob.id]: {
    status: "dnd",
    activities: [{
      type: 0, name: "Factorio", application_id: FACTORIO, session_id: BOB_SESSION,
      timestamps: { start: fakeStarted - 42 * 60_000 },
      buttons: ["Join the factory", "Mod list"],
    }],
  },
  [users.carol.id]: {
    status: "idle",
    activities: [
      { type: 4, name: "Custom Status", state: "back later\nafter dinner, probably", emoji: { name: "🌙", id: null } },
      {
        type: 2, name: "Spotify", details: "Weightless", state: "Marconi Union", sync_id: "6kkwzB6hXLIONkEk9JciA6",
        party: { id: `spotify:${users.carol.id}` }, flags: 48,
        timestamps: { start: fakeStarted - 80_000, end: fakeStarted - 80_000 + 8 * 60_000 },
        assets: { large_image: "spotify:ab67616d0000b273fake", large_text: "Distance" },
      },
    ],
  },
  [users.dave.id]: { status: "offline", activities: [] },
};

export const DETECTABLE_GAMES = [{ id: "123456789012345680", name: "Detected Fixture",
  description: "Discard this unrelated catalogue metadata when caching",
  executables: [
    { os: "linux", name: "icebreak_detected_game", is_launcher: false },
    { os: "darwin", name: "icebreak_detected_game", is_launcher: false },
    { os: "win32", name: "icebreak_detected_game.exe", is_launcher: false }
  ], third_party_skus: [] }];
