// "Server" itself: its settings, MFA, profile, invites and incidents.
import { ALICE, GENERAL, GUILD, MODS } from "../base/config.ts";
import { users, type User } from "../base/users.ts";
import { iso, JOINED_AT } from "../base/ids.ts";
import { wireUser } from "../base/looks.ts";
import { json } from "../base/http.ts";
import { removed } from "../chat/members.ts";
import { resetManaging } from "./managing.ts";
import { leftServer } from "./channels.ts";
import { expressions, SERVER_EMOJIS, SERVER_STICKERS } from "./expressions.ts";
import { invites } from "../app/invites_events.ts";
import { integrations, INTEGRATIONS, webhooks, WEBHOOKS } from "./integrations.ts";

// Server Settings. GET /guilds/{id}/profile gives "Server"'s profile as
// Server Profile and the card of Bob's tag, "BOB", show it, with its tag and
// badge. PRIVATE_GUILD, a server Alice isn't in that shows its profile only
// to its members, answers 403 Missing Access, as Discord does, and any other
// server 404. PATCH changes its name, icon (a data URI, served back from the
// CDN as it came, or null), description, banner colour, traits, games and
// visibility (api/server_profile.ts), as Manage Server allows, answering with
// the profile and GUILD_UPDATE. POST /_control/guild-reset puts "Server" back
// as it started.
// Two-factor authentication: POST /_control/mfa, with an optional JSON body
// {"methods": ["totp", ...], "code": "123456"}, has Discord hold back
// moderation (a member's PATCH, a kick, a ban, a role), channel changes and
// Server Settings' saves with 401 code 60003 and a ticket, as a server that
// requires 2FA for moderation does; `?off` stops it. POST /mfa/finish takes
// the code, "password" as the password, or "12345678" as a backup code, and
// answers with a token the request goes again with in
// X-Discord-MFA-Authorization; anything else is code 60008. POST
// /auth/mfa/sms/send answers with a hidden phone number. GET
// /_control/mfa lists the confirmations tried. POST /_control/guild sets
// the boost level and features, as `{"premium_tier": 2, "features":
// ["BANNER"]}`, the owner, as `{"owner": "<user id>"}`, and whether Alice
// has 2FA on, as `{"alice_mfa": true}`, which USER_UPDATE tells her.
// Safety Setup: PATCH /guilds/{id} takes `verification_level`, 0 to 4,
// and `explicit_content_filter`, 0 to 2, a Community server neither the
// lowest, `safety_alerts_channel_id`, a text channel or null, and `features`,
// which sets Discord's mutable ones (MUTABLE_FEATURES) and leaves the rest;
// PRUNE_REQUIRES_ADMIN is the owner's to set. POST /guilds/{id}/mfa `{"level": 1}` has moderators need 2FA,
// as /_control/mfa does, or 0 not; only the owner may, with 2FA on, and
// Discord asks her to confirm it.
// Server Tag: the same PATCH takes `tag`, 2 to 4 letters or numbers or null,
// `badge`, `badge_color_primary` and `badge_color_secondary` once the server
// has GUILD_TAGS, and a pack's badge with that pack's feature. PATCH
// /guilds/{id}/vanity-url `{"code"}` sets the custom invite link with
// VANITY_URL or at level 3, 2 to 25 letters, numbers or hyphens, or clears it;
// "taken" is someone else's.
const SERVER_SETTINGS = {
  name: "Server",
  icon: "server1" as string | null,
  description: null as string | null,
  system_channel_id: GENERAL as string | null,
  system_channel_flags: 0,
  default_message_notifications: 1,
  afk_channel_id: null as string | null,
  safety_alerts_channel_id: null as string | null,
  afk_timeout: 300,
  banner: null as string | null,
  splash: null as string | null,
  premium_progress_bar_enabled: false,
  widget_enabled: false,
  widget_channel_id: null as string | null,
  brand_color_primary: undefined as string | undefined,
  traits: [] as { emoji_id: null; emoji_name: string | null; emoji_animated: boolean; label: string; position: number }[],
  game_application_ids: [] as string[],
  visibility: 1,
  premium_tier: 0,
  features: [] as string[],
  verification_level: 0,
  explicit_content_filter: 0,
  // Access: who may see the server and how they join, and the owner's level.
  visibility: 2,
  owner_configured_content_level: null as number | null,
  // Community.
  rules_channel_id: null as string | null,
  public_updates_channel_id: null as string | null,
  safety_alerts_channel_id: null as string | null,
  preferred_locale: "en-US",
  owner: users.bob.id,
  alice_mfa: false,
  invites_disabled_until: null as string | null,
  dms_disabled_until: null as string | null,
  // Her tag, which Bob wears; see wireUser. Its picture is the one wireUser
  // names until a badge is saved, then one drawn from its colours.
  tag: "BOB" as string | null,
  badge: 0,
  badge_color_primary: "#ff0000",
  badge_color_secondary: "#800000",
  badge_hash: "bobtag",
  visibility: 1,
  vanity_url_code: null as string | null,
  // The code PUT /guilds/{id}/pincode "emailed" last.
  pincode: null as string | null,
};

/** The Activity Feed turned on and off, of which a server has one at most. */
export const ACTIVITY_FEED = ["ACTIVITY_FEED_ENABLED_BY_USER", "ACTIVITY_FEED_DISABLED_BY_USER"];

/** The features a PATCH of the guild may set. */
export const MUTABLE_FEATURES = [
  ...ACTIVITY_FEED,
  "COMMUNITY",
  "DISCOVERABLE",
  "INVITES_DISABLED",
  "ENABLED_MODERATION_EXPERIENCE_FOR_NON_COMMUNITY",
  "NON_COMMUNITY_RAID_ALERTS",
  "PRUNE_REQUIRES_ADMIN",
  "RAID_ALERTS_DISABLED",
];

export const serverSettings = { ...SERVER_SETTINGS };

export const mfa = {
  on: false,
  methods: ["totp"] as string[],
  code: "123456",
  tickets: new Set<string>(),
  tokens: new Set<string>(),
  tried: [] as { mfa_type: string; data: string }[],
};

export function resetGuild() {
  Object.assign(serverSettings, SERVER_SETTINGS);
  resetManaging();
  expressions.emojis = SERVER_EMOJIS();
  expressions.stickers = SERVER_STICKERS();
  expressions.pictures.clear();
  revokedInvites.clear();
  webhooks.length = 0;
  webhooks.push(...WEBHOOKS());
  integrations.length = 0;
  integrations.push(...INTEGRATIONS());
  Object.assign(mfa, { on: false, methods: ["totp"], code: "123456" });
  mfa.tickets.clear();
  mfa.tokens.clear();
  mfa.tried.length = 0;
}

/** Whether Discord holds `method` on `path` back for 2FA while it's on. */
export function needsMfa(method: string, path: string): boolean {
  // Discord always asks the owner to confirm this, as she has 2FA on.
  if (method === "POST" && /^\/guilds\/\d+\/mfa$/.test(path)) return serverSettings.alice_mfa;
  if (!mfa.on) return false;
  if (method === "PATCH" && /^\/guilds\/\d+(\/profile|\/vanity-url)?$/.test(path)) return true;
  if (method !== "GET" && /^\/guilds\/\d+\/roles/.test(path)) return true;
  if ((method === "POST" || method === "PATCH") && /^\/guilds\/\d+\/channels$/.test(path)) return true;
  if ((method === "PATCH" || method === "DELETE") && /^\/channels\/\d+$/.test(path)) return true;
  if ((method === "PUT" || method === "DELETE") && /^\/channels\/\d+\/permissions\/\d+$/.test(path)) return true;
  return method !== "GET" && /^\/guilds\/\d+\/(members|bans)\/\d+/.test(path);
}

/** Discord's 401 for a request held back for 2FA, unless it carries a token. */
export function heldForMfa(req: Request): Response | null {
  const token = req.headers.get("x-discord-mfa-authorization");
  if (token !== null && mfa.tokens.has(token)) return null;
  const ticket = `ticket-${mfa.tickets.size + 1}`;
  mfa.tickets.add(ticket);
  return json({
    message: "Two factor is required for this operation",
    code: 60003,
    mfa: { ticket, methods: mfa.methods.map((type) => ({ type, backup_codes_allowed: true })) },
  }, 401);
}

/** "Server"'s profile, as GET /guilds/{id}/profile answers. */
export function guildProfile() {
  return {
    id: GUILD,
    name: serverSettings.name,
    icon_hash: serverSettings.icon,
    description: serverSettings.description,
    member_count: Object.keys(users).length,
    online_count: 1,
    brand_color_primary: serverSettings.brand_color_primary,
    banner_hash: null,
    game_application_ids: serverSettings.game_application_ids,
    game_activity: {},
    tag: serverSettings.tag,
    badge: serverSettings.badge,
    badge_color_primary: serverSettings.badge_color_primary,
    badge_color_secondary: serverSettings.badge_color_secondary,
    badge_hash: serverSettings.badge_hash,
    traits: serverSettings.traits,
    // Only the community ones, as Discord lists here.
    features: serverSettings.features.filter((feature) => ["COMMUNITY", "DISCOVERABLE", "PARTNERED", "VERIFIED"].includes(feature)),
    visibility: serverSettings.visibility,
    premium_tier: serverSettings.premium_tier,
    premium_subscription_count: 0,
    custom_banner_hash: null,
  };
}

/** "Server"'s paused invites and DMs, as its `incidents_data`. */
export function incidents() {
  const { invites_disabled_until, dms_disabled_until } = serverSettings;
  if (!invites_disabled_until && !dms_disabled_until) return null;
  return { invites_disabled_until, dms_disabled_until, raid_detected_at: null, dm_spam_detected_at: null };
}

/** How "Server"'s members joined: when, and Discord's `join_source_type`
 *  and invite code. */
export const DAY = 86_400_000;

const memberSources: Record<string, [number, number, string | null]> = {
  [users.bob.id]: [Date.parse("2026-01-01T09:00:00Z"), 0, null],
  [ALICE]: [Date.parse(JOINED_AT), 6, "server"],
  [users.carol.id]: [Date.parse(JOINED_AT) + 14 * DAY, 5, "carol1"],
  [users.dave.id]: [Date.parse(JOINED_AT) + 30 * DAY, 3, null],
};

/** Members added by POST /_control/members. */
export const extraMembers: User[] = [];

export let membersIndexing = false;
export function setMembersIndexing<T extends typeof membersIndexing>(value: T): T {
  membersIndexing = value;
  return value;
}

/** "Server"'s members as Members searches them. */
export function searchable() {
  const start = Date.parse(JOINED_AT) + 31 * DAY;
  return [
    ...Object.values(users).filter((user) => !removed.has(user.id) && !(user.id === ALICE && leftServer)),
    ...extraMembers,
  ].map((user, index) => {
    const [joined, ...source] = memberSources[user.id] ?? [start + index * 60_000, 5, "fill"];
    return { user, joined, source: source as [number, string | null] };
  });
}

/** Invites to "Server" that others made; Alice's are in `invites`. */
export const revokedInvites = new Set<string>();

export function serverInvites() {
  const made = Date.parse(JOINED_AT);
  const others = [
    { code: "bobinvite", inviter: wireUser(users.bob), max_age: 0, max_uses: 0, uses: 12, created_at: iso(made), roles: [] },
    { code: "carol1", inviter: wireUser(users.carol), max_age: 604800, max_uses: 10, uses: 3, created_at: iso(Date.now() - DAY), roles: [MODS] },
  ].map((invite) => ({ ...invite, type: 0, temporary: false, flags: 0, guild_id: GUILD, channel: { id: GENERAL, type: 0, name: "general" } }));
  const alices = (invites as any[])
    .filter((invite) => invite.guild_id === GUILD)
    .map(({ location: _, guild: __, ...invite }) => invite);
  return [...others, ...alices].filter((invite) => !revokedInvites.has(invite.code));
}
