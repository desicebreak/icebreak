// Snowflakes, times and permission bits.
import { DISCORD_EPOCH } from "./config.ts";

export const HISTORY_START = Date.UTC(2026, 9, 1, 9, 0, 0);

export const JOINED_AT = "2026-09-01T09:00:00.000000+00:00";

export const bit = (n: number) => 2 ** n;

// Invite, view, send, embed, attach, read history, react, connect, speak,
// voice activity, change one's own nickname, make public and private threads
// and write in them, and post polls: Discord's defaults for @everyone.
// Discord's defaults for @everyone, among them using apps' commands (31), the
// soundboard (42) and other servers' sounds (45).
export const EVERYONE = [0, 10, 11, 14, 15, 16, 6, 20, 21, 25, 26, 31, 35, 36, 38, 42, 45, 49].reduce((sum, n) => sum + bit(n), 0);

// Kick, ban, view the audit log, manage nicknames, manage roles, moderate
// members, and mute, deafen and move members in voice.
export const MODERATION = [1, 2, 7, 27, 28, 40, 22, 23, 24].reduce((sum, n) => sum + bit(n), 0);

export function snowflake(ms: number, increment = 0): string {
  return (((BigInt(ms) - DISCORD_EPOCH) << 22n) | BigInt(increment)).toString();
}

export function iso(ms: number): string {
  return new Date(ms).toISOString().replace("Z", "000+00:00");
}

export function timeOf(id: string): number {
  return Number((BigInt(id) >> 22n) + DISCORD_EPOCH);
}
