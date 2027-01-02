// Members, their roles, nicknames and server profiles, bans and the audit log.
import { ALICE, CREW, GENERAL, GUILD, LEADS, MODS, STAFF } from "../base/config.ts";
import { users, type User } from "../base/users.ts";
import { bit, JOINED_AT, snowflake } from "../base/ids.ts";
import { serverLooks, wireStyle, wireUser } from "../base/looks.ts";
import { voice } from "../voice/voice_state.ts";

// --- Server members ---------------------------------------------------------
// "Server"'s members as its member menu changes them: roles, nicknames and
// timeouts, and who was kicked or banned. Bob owns it and is a Mod
// everywhere his member object goes, so his name takes its colour. Alice is
// Staff and Crew; Carol, a Lead, ranks above her, and Dave, with no role,
// below. PATCH /guilds/{id}/members/@me renames Alice, and PATCH
// /guilds/{id}/members/{user} renames others or times them out; PUT and
// DELETE .../members/{user}/roles/{role} give and take roles, DELETE
// .../members/{user} kicks, and PUT /guilds/{id}/bans/{user} bans, each as
// far as Alice's roles allow, as Discord checks them. Given Mods, she may
// delete others' messages in "Server", as she can't otherwise. POST
// /_control/timeout-alice with a number of seconds has Bob time her out, which
// leaves her only reading "Server" as it does in Discord, and 0 ends it. Staff may also mute,
// deafen and move members in voice: PATCH .../members/{user} with `mute`,
// `deaf` or `channel_id`, null to disconnect them, changes the voice state
// of someone in the server's voice, which VOICE_STATE_UPDATE says, and GET
// /_control/voice-changes lists each. POST /_control/voice-reset puts Carol
// and Dave back in the Lounge as they started. Each answers with
// GUILD_MEMBER_UPDATE, or GUILD_MEMBER_REMOVE and GUILD_BAN_ADD, and the
// member list's operations. GET /_control/audit-log lists the reasons given,
// and POST /_control/members-reset puts everyone back but keeps the log.
// Members have server profiles too: Carol a server avatar, Bob a server
// bio. Alice changes hers as Discord's per-server profile editor does: her
// nickname and server avatar with PATCH /guilds/{id}/members/@me, which
// answers with GUILD_MEMBER_UPDATE, and her banner, bio and pronouns with
// PATCH /guilds/{id}/profile/@me, which has no gateway event. An empty
// value or null goes back to her main profile. A picture, a data URI, is
// served back from the CDN as it came; the avatar, banner and bio need
// Nitro, as on Discord: `--nitro`, or POST /_control/nitro (see below).
// GET /_control/server-profile shows hers.
// Alice changes her main profile as Discord's profile editor does: her
// display name and avatar with PATCH /users/@me, and her bio, pronouns,
// banner and banner colour with PATCH /users/@me/profile, each answered
// with USER_UPDATE. An empty display name goes by her username, and null
// takes a picture or colour away. The banner needs Nitro, and an animated
// avatar Nitro or Classic, here `--nitro`. PUT /users/@me/clan with
// {identity_guild_id, identity_enabled} chooses the server tag she wears,
// "CREW" for "Server", or takes it off with null. GET /_control/profile shows
// hers, and POST /_control/profile-reset puts it back as it started.
export const memberRoles = new Map<string, string[]>();

export const memberNicks = new Map<string, string>();

/** Server profiles by user: avatar and banner hashes, bio and pronouns. */
const serverProfiles = new Map<string, { avatar: string | null; banner: string | null; bio: string; pronouns: string }>();

/** Alice's main profile, which PATCH /users/@me/profile changes. */
export const aliceProfile = { bio: "", pronouns: "", banner: null as string | null, accent_color: null as number | null };

/** Pictures uploaded as avatars and banners, by hash, served from the CDN. */
export const uploadedPictures = new Map<string, { type: string; data: Uint8Array }>();

export function serverProfile(id: string) {
  let profile = serverProfiles.get(id);
  if (!profile) {
    profile = { avatar: null, banner: null, bio: "", pronouns: "" };
    serverProfiles.set(id, profile);
  }
  return profile;
}

export const timeouts = new Map<string, string>();

export const removed = new Set<string>();

/** "Server"'s bans by user id, as Bans lists them: two from before, and
 *  those Alice makes. GET /guilds/{id}/bans pages through them by id, as
 *  Discord does, `/bans/search` finds them by name or id, and DELETE lifts
 *  one, with GUILD_BAN_REMOVE. POST /_control/bans with `{"count": n}` adds
 *  n more, for paging; members-reset puts back the two. */
export const bans = new Map<string, { user: ReturnType<typeof wireUser>; reason: string | null }>();

export const BANNED: User[] = [
  { id: "1400000000000000901", username: "mallory", global_name: "Mallory", avatar: null },
  { id: "1400000000000000902", username: "trent_42", global_name: null, avatar: null },
];

/** What Alice's PATCH of a member changed in voice, oldest first, for GET
 *  /_control/voice-changes. */
export const voiceChanges: Record<string, unknown>[] = [];

export const auditLog: { action: string; user: string; reason: string | null }[] = [];

/** The server's audit log as Discord keeps it, oldest first: a few entries
 *  by Bob and Alice from before the run, then each kick, ban, unban,
 *  timeout and server settings change Alice makes. GET
 *  /guilds/{id}/audit-logs lists it newest first, 50 at a time, with
 *  `before`, `user_id`, `target_id` and `action_type`, as Audit Log and Bans ask, and the users
 *  it names. POST /_control/audit-entries with `{"count": n}` adds n of
 *  Bob's message deletions, for paging, or with `"varied": true` a month of
 *  every common kind (audit_varied.ts); POST /_control/audit-reset puts
 *  back the seeded entries alone. */
export type AuditEntry = {
  id: string;
  action_type: number;
  target_id: string | null;
  user_id: string | null;
  reason?: string;
  changes?: { key: string; old_value?: unknown; new_value?: unknown }[];
  options?: Record<string, string>;
};

export const auditEntries: AuditEntry[] = [];

let auditIncrement = 0;

export function logAudit(action_type: number, target_id: string | null, extra: Partial<AuditEntry> = {}, user = ALICE, ms = Date.now()) {
  auditEntries.push({ id: snowflake(ms, auditIncrement++ % 4096), action_type, target_id, user_id: user, ...extra });
  auditEntries.sort((a, b) => (BigInt(a.id) < BigInt(b.id) ? -1 : 1));
}

export function seedAudit() {
  auditEntries.length = 0;
  const [now, minute, day] = [Date.now(), 60_000, 86_400_000];
  const bob = users.bob.id;
  logAudit(1, GUILD, { changes: [{ key: "verification_level", old_value: 0, new_value: 1 }] }, bob, now - 3 * day);
  logAudit(13, GENERAL, {
    options: { id: MODS, type: "0", role_name: "Mods" },
    changes: [
      { key: "id", new_value: MODS },
      { key: "type", new_value: 0 },
      { key: "allow", new_value: String(bit(13) + bit(51)) },
      { key: "deny", new_value: "0" },
    ],
  }, bob, now - 2 * day);
  logAudit(22, BANNED[0]!.id, { reason: "Spamming invites in #general" }, bob, now - 26 * 3_600_000);
  logAudit(22, BANNED[1]!.id, {}, bob, now - 25 * 3_600_000);
  // Two close together, which Audit Log shows as one row.
  logAudit(24, users.carol.id, { changes: [{ key: "nick", new_value: "Caz" }] }, bob, now - 90 * minute);
  logAudit(24, users.carol.id, { changes: [{ key: "nick", old_value: "Caz", new_value: "Carol B" }] }, bob, now - 80 * minute);
  logAudit(31, LEADS, {
    changes: [{ key: "permissions", old_value: "0", new_value: String(bit(13) + bit(27)) }],
  }, ALICE, now - 20 * minute);
}

export function resetMembers() {
  memberRoles.clear();
  memberRoles.set(ALICE, [CREW, STAFF]);
  memberRoles.set(users.bob.id, [MODS]);
  memberRoles.set(users.carol.id, [LEADS]);
  memberNicks.clear();
  serverProfiles.clear();
  serverProfile(users.carol.id).avatar = "carol-server";
  serverProfile(users.bob.id).bio = "Keeps #general tidy.";
  timeouts.clear();
  removed.clear();
  bans.clear();
  bans.set(BANNED[0]!.id, { user: wireUser(BANNED[0]!), reason: "Spamming invites in #general" });
  bans.set(BANNED[1]!.id, { user: wireUser(BANNED[1]!), reason: null });
}

function serverLook(user: User) {
  const look = serverLooks[user.id];
  if (!look) return {};
  return {
    avatar_decoration_data: look.decoration
      ? { asset: `a_${look.decoration}`, sku_id: look.decoration, expires_at: null }
      : null,
    collectibles: look.nameplate
      ? { nameplate: { sku_id: look.nameplate.sku, asset: "nameplates/x/", label: "A nameplate", palette: look.nameplate.palette } }
      : null,
    display_name_styles: look.style ? wireStyle(look.style) : null,
  };
}

export function member(user: User, roles: string[] = memberRoles.get(user.id) ?? []) {
  return {
    user: wireUser(user),
    user_id: user.id,
    roles,
    nick: memberNicks.get(user.id) ?? null,
    communication_disabled_until: timeouts.get(user.id) ?? null,
    avatar: serverProfiles.get(user.id)?.avatar ?? null,
    banner: serverProfiles.get(user.id)?.banner ?? null,
    ...serverLook(user),
    joined_at: JOINED_AT,
    premium_since: null,
    deaf: voice.get(user.id)?.deaf ?? false,
    mute: voice.get(user.id)?.mute ?? false,
    pending: false,
    flags: 0,
  };
}
