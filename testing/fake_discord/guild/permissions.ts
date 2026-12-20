// Server roles, ranks and Alice's permissions.
import { ALICE, BOTS, CREW, GUILD, LEADS, MODS, STAFF } from "../base/config.ts";
import { bit, EVERYONE, MODERATION } from "../base/ids.ts";
import { memberRoles, timeouts } from "../chat/members.ts";
import { serverSettings } from "./guild.ts";

/** A role of "Server" as Discord sends it. */
export function serverRole(id: string, name: string, permissions: number, position: number, color = 0, hoist = false, mentionable = false) {
  return {
    id, name, permissions: String(permissions), position, color, hoist, managed: false, mentionable, flags: 0,
    colors: { primary_color: color, secondary_color: null as number | null, tertiary_color: null as number | null },
    icon: null as string | null, unicode_emoji: null as string | null, description: null as string | null,
  };
}

// "Server"'s roles, which Roles in its settings changes as Discord's client
// does: POST /guilds/{id}/roles makes one at position 1, PATCH
// /guilds/{id}/roles moves them, PATCH and DELETE .../roles/{role} change
// and delete one, GET .../roles/member-counts and .../roles/{role}/member-ids
// list who holds them, and PATCH .../roles/{role}/members gives one to
// several members. Each takes Manage Roles and a role below Alice's
// highest, and grants only what Alice holds, as Discord checks them, and
// sends GUILD_ROLE_CREATE, GUILD_ROLE_UPDATE or GUILD_ROLE_DELETE. POST
// /_control/roles-reset puts them back.
export const SERVER_ROLES = () => [
  serverRole(GUILD, "@everyone", EVERYONE, 0),
  serverRole(MODS, "Mods", bit(13), 1, 3447003, true, true),
  serverRole(BOTS, "Bots", 0, 2),
  // Crew may manage channels, the server and pin messages, and add emoji
  // and stickers.
  serverRole(CREW, "Crew", bit(4) + bit(5) + bit(51) + bit(43), 3),
  serverRole(STAFF, "Staff", MODERATION, 4),
  serverRole(LEADS, "Leads", 0, 5),
];

export const serverRoles = SERVER_ROLES();

export let madeRoles = 0;
export function setMadeRoles<T extends typeof madeRoles>(value: T): T {
  madeRoles = value;
  return value;
}

/** The highest position of a member's roles; the owner is above all. */
export function rank(user: string): number {
  if (user === serverSettings.owner) return Infinity;
  const positions = (memberRoles.get(user) ?? []).map((id) => serverRoles.find((role) => role.id === id)?.position ?? 0);
  return Math.max(0, ...positions);
}

/** A member's permissions in "Server", as a BigInt: everything for the owner and administrators,
 * and only viewing channels and reading their history for others while timed out. */
export function serverPermissions(user: string): bigint {
  const all = (1n << 53n) - 1n;
  if (user === serverSettings.owner) return all;
  let held = BigInt(EVERYONE);
  for (const id of memberRoles.get(user) ?? []) held |= BigInt(serverRoles.find((role) => role.id === id)?.permissions ?? "0");
  if (held & (1n << 3n)) return all;
  const until = timeouts.get(user);
  return until !== undefined && Date.parse(until) > Date.now() ? held & BigInt(bit(10) + bit(16)) : held;
}

/** Whether Alice may do what `permission`, a bit number, allows to `user`: she holds it and outranks them. */
export function aliceMay(permission: number, user?: string): boolean {
  const holds = (serverPermissions(ALICE) & (1n << BigInt(permission))) !== 0n;
  return holds && (user === undefined || (user !== ALICE && rank(ALICE) > rank(user)));
}

/** A channel's or category's change to the permissions of a role (type 0) or member (1). */
export type Overwrite = { id: string; type: number; allow: string; deny: string };

/** Alice's permissions in a channel or category of "Server": the server's, then its
 * overwrites for @everyone, her roles and her, as Discord works them out. */
export function alicePermissionsIn(channel: { permission_overwrites: unknown[] }): bigint {
  let held = serverPermissions(ALICE);
  if (held === (1n << 53n) - 1n) return held;
  const overwrites = channel.permission_overwrites as Overwrite[];
  const apply = (allow: bigint, deny: bigint) => {
    held = (held & ~deny) | allow;
  };
  const everyone = overwrites.find((overwrite) => overwrite.type === 0 && overwrite.id === GUILD);
  if (everyone) apply(BigInt(everyone.allow), BigInt(everyone.deny));
  const mine = memberRoles.get(ALICE) ?? [];
  let [allow, deny] = [0n, 0n];
  for (const overwrite of overwrites) {
    if (overwrite.type === 0 && mine.includes(overwrite.id)) {
      allow |= BigInt(overwrite.allow);
      deny |= BigInt(overwrite.deny);
    }
  }
  apply(allow, deny);
  const hers = overwrites.find((overwrite) => overwrite.type === 1 && overwrite.id === ALICE);
  if (hers) apply(BigInt(hers.allow), BigInt(hers.deny));
  return held;
}

/** Whether Alice may set `overwrites` on a channel: Manage Roles there, and only bits she
 * holds in the server, unless an overwrite there gives her Manage Roles, as Discord checks. */
export function mayOverwrite(channel: { permission_overwrites: unknown[] }, overwrites: Overwrite[]): boolean {
  const manageRoles = 1n << 28n;
  if ((alicePermissionsIn(channel) & manageRoles) === 0n) return false;
  const held = serverPermissions(ALICE);
  const mine = memberRoles.get(ALICE) ?? [];
  const granted = (channel.permission_overwrites as Overwrite[]).some((overwrite) =>
    (BigInt(overwrite.allow) & manageRoles) !== 0n &&
    (overwrite.type === 1 ? overwrite.id === ALICE : overwrite.id === GUILD || mine.includes(overwrite.id)));
  const bits = overwrites.reduce((sum, overwrite) => sum | BigInt(overwrite.allow) | BigInt(overwrite.deny), 0n);
  return granted || (held & bits) === bits;
}

/** An overwrite from a request's body, as Discord keeps it. */
export function overwriteOf(body: any, id = String(body?.id)): Overwrite {
  const bits = (value: unknown) => String(BigInt(typeof value === "string" || typeof value === "number" ? value : 0));
  return { id, type: Number(body?.type) === 1 ? 1 : 0, allow: bits(body?.allow), deny: bits(body?.deny) };
}
