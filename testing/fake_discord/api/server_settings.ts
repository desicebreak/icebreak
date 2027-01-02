// Server Settings: profile, roles, members, invites and onboarding.
import { ALICE, GENERAL, GUILD, PRIVATE_GUILD } from "../base/config.ts";
import { userById, users, type User } from "../base/users.ts";
import { iso, snowflake } from "../base/ids.ts";
import { empty, json, notFound } from "../base/http.ts";
import { logAudit, member, memberNicks, memberRoles, removed, timeouts } from "../chat/members.ts";
import { keepPicture } from "../chat/profiles.ts";
import { memberVerifications, onboardingResponses } from "../chat/request_logs.ts";
import { dispatch } from "../gateway/gateway.ts";
import {
  aliceMay,
  madeRoles,
  rank,
  serverPermissions,
  serverRole,
  serverRoles,
  setMadeRoles,
} from "../guild/permissions.ts";
import {
  guildProfile,
  incidents,
  membersIndexing,
  revokedInvites,
  searchable,
  serverInvites,
  serverSettings,
  setMembersIndexing,
} from "../guild/guild.ts";
import { presences } from "../guild/presence.ts";
import { guild } from "../guild/guild_wire.ts";
import { changeMembers, memberUpdated } from "../guild/member_list.ts";
import { profileChanges } from "./server_profile.ts";
import { changeTag } from "./server_tag.ts";

export async function serverSettingsRoutes(req: Request, path: string, origin: string, url: URL, method: string, login: string | null, where: () => string | undefined): Promise<Response | null> {
  let m: RegExpMatchArray | null;

  // "Server"'s profile in Server Settings; see "Server Settings" above.
  if ((m = path.match(/^\/guilds\/(\d+)\/profile$/))) {
    if (m[1] === PRIVATE_GUILD && method === "GET") return json({ message: "Missing Access", code: 50001 }, 403);
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (method === "GET") return json(guildProfile());
    if (method === "PATCH") {
      if (!aliceMay(5)) return json({ message: "Missing Permissions", code: 50013 }, 403);
      const body: any = await req.json().catch(() => ({}));
      const invalid = (field: string, code: string, message: string) =>
        json({ message: "Invalid Form Body", code: 50035, errors: { [field]: { _errors: [{ code, message }] } } }, 400);
      if ("name" in body && (typeof body.name !== "string" || body.name.trim().length < 2 || body.name.length > 100)) {
        return invalid("name", "BASE_TYPE_BAD_LENGTH", "Must be between 2 and 100 in length.");
      }
      if (typeof body.description === "string" && body.description.length > 300) {
        return invalid("description", "BASE_TYPE_MAX_LENGTH", "Must be 300 or fewer in length.");
      }
      const changes = profileChanges(body);
      if (Array.isArray(changes)) return invalid(...changes);
      let icon: string | null | undefined;
      if ("icon" in body) {
        const kept = body.icon === null ? { hash: null } : keepPicture(body.icon);
        if ("error" in kept) return invalid("icon", "IMAGE_INVALID", kept.error);
        icon = kept.hash;
      }
      const refused = changeTag(body);
      if (refused) return refused;
      if (typeof body.name === "string") serverSettings.name = body.name.trim();
      if ("description" in body) serverSettings.description = body.description || null;
      if ("visibility" in body) {
        if (![1, 2, 3].includes(body.visibility)) return invalid("visibility", "BASE_TYPE_CHOICES", "Value must be one of {1, 2, 3}.");
        serverSettings.visibility = body.visibility;
      }
      if (icon !== undefined) serverSettings.icon = icon;
      Object.assign(serverSettings, changes);
      const { properties } = guild();
      dispatch("GUILD_UPDATE", { ...properties, roles: serverRoles, emojis: guild().emojis });
      return json(guildProfile());
    }
  }

  // A server's preview, as the card of one of its emoji shows it: the
  // partial guild object with all its partial fields, counts included; see
  // "The server has two custom emoji" above.
  if (method === "GET" && (m = path.match(/^\/guilds\/(\d+)\/preview$/))) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    const { properties } = guild();
    const around = Object.values(users).filter(
      (user) => (presences[user.id]?.status ?? "offline") !== "offline",
    );
    return json({
      id: GUILD,
      name: properties.name,
      icon: properties.icon,
      description: properties.description,
      splash: properties.splash,
      discovery_splash: null,
      features: properties.features,
      emojis: guild().emojis,
      stickers: guild().stickers,
      approximate_member_count: Object.keys(users).length,
      approximate_presence_count: around.length,
    });
  }

  // "Server"'s roles; see "Server"'s roles above.
  if ((m = path.match(/^\/guilds\/(\d+)\/roles(?:\/(\d+|member-counts))?(?:\/(members|member-ids))?$/))) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    const [which, part] = [m[2], m[3]];
    const refused = () => json({ message: "Missing Permissions", code: 50013 }, 403);
    const invalid = (field: string, code: string, message: string) =>
      json({ message: "Invalid Form Body", code: 50035, errors: { [field]: { _errors: [{ code, message }] } } }, 400);
    const holders = (role: string) => [...memberRoles].filter(([, roles]) => roles.includes(role)).map(([user]) => user);
    if (method === "GET" && which === "member-counts") {
      return json(Object.fromEntries(serverRoles.filter((role) => role.id !== GUILD).map((role) => [role.id, holders(role.id).length])));
    }
    if (method === "GET" && which === undefined) return json(serverRoles);
    if (!aliceMay(28)) return refused();
    // Below her highest role, as Discord asks of anyone but the owner.
    const below = (role: { position: number }) => role.position < rank(ALICE);
    const held = serverPermissions(ALICE);
    const grants = (permissions: unknown) => {
      const wanted = BigInt(String(permissions ?? "0"));
      return (wanted & ~held) === 0n;
    };
    const updated = (role: (typeof serverRoles)[number]) => dispatch("GUILD_ROLE_UPDATE", { guild_id: GUILD, role });
    if (method === "POST" && which === undefined) {
      const body: any = await req.json().catch(() => ({}));
      if (!grants(body.permissions)) return refused();
      setMadeRoles(madeRoles + (1));
      const role = serverRole(snowflake(Date.now(), madeRoles), String(body.name ?? "new role").slice(0, 100), 0, 1, Number(body.color) || 0);
      role.permissions = String(body.permissions ?? "0");
      for (const known of serverRoles) {
        if (known.id !== GUILD) {
          known.position += 1;
          updated(known);
        }
      }
      serverRoles.push(role);
      dispatch("GUILD_ROLE_CREATE", { guild_id: GUILD, role });
      return json(role);
    }
    if (method === "PATCH" && which === undefined) {
      const body: any = await req.json().catch(() => []);
      if (!Array.isArray(body)) return invalid("_", "BASE_TYPE_ARRAY", "Must be an array.");
      const moves = body.map((move: any) => ({ role: serverRoles.find((known) => known.id === String(move.id)), position: Number(move.position) }));
      // Roles above hers may be listed, as Discord's client lists every
      // role, so long as they stay where they are.
      const refusedMove = ({ role, position }: { role?: (typeof serverRoles)[number]; position: number }) =>
        !role || role.id === GUILD || (role.position !== position && (!below(role) || !below({ position })));
      if (moves.some(refusedMove)) return refused();
      changeMembers(() => {
        for (const { role, position } of moves) {
          role!.position = position;
          updated(role!);
        }
      });
      return json(serverRoles);
    }
    const role = serverRoles.find((known) => known.id === which);
    if (!role) return notFound("Unknown Role", 10011);
    // Anyone who manages roles sees who holds one, a higher one too.
    if (method === "GET" && part === "member-ids") return json(holders(role.id).slice(0, 100));
    if (!below(role)) return refused();
    if (method === "PATCH" && part === "members") {
      const body: any = await req.json().catch(() => ({}));
      const ids: string[] = Array.isArray(body.member_ids) ? body.member_ids.map(String) : [];
      if (role.id === GUILD || role.managed) return refused();
      const added: Record<string, unknown> = {};
      changeMembers(() => {
        for (const id of ids) {
          const user = userById.get(id);
          if (!user || removed.has(id)) continue;
          memberRoles.set(id, [...(memberRoles.get(id) ?? []).filter((known) => known !== role.id), role.id]);
          memberUpdated(user);
          added[id] = member(user);
        }
      });
      return json(added);
    }
    if (method === "PATCH" && part === undefined) {
      const body: any = await req.json().catch(() => ({}));
      if ("name" in body && (typeof body.name !== "string" || body.name.trim() === "" || body.name.length > 100)) {
        return invalid("name", "BASE_TYPE_BAD_LENGTH", "Must be between 1 and 100 in length.");
      }
      if ("permissions" in body && !grants(body.permissions)) return refused();
      let icon: string | null | undefined;
      if ("icon" in body) {
        if (body.icon !== null && serverSettings.premium_tier < 2 && !serverSettings.features.includes("ROLE_ICONS")) {
          return invalid("icon", "GUILD_FEATURE_REQUIRED", "This server needs boost level 2 for that.");
        }
        const kept = body.icon === null ? { hash: null } : keepPicture(body.icon);
        if ("error" in kept) return invalid("icon", "IMAGE_INVALID", kept.error);
        icon = kept.hash;
      }
      changeMembers(() => {
        if (typeof body.name === "string") role.name = body.name.trim();
        if ("permissions" in body) role.permissions = String(body.permissions);
        if ("color" in body) role.color = Number(body.color) || 0;
        role.colors = body.colors ?? { primary_color: role.color, secondary_color: null, tertiary_color: null };
        if ("hoist" in body) role.hoist = !!body.hoist;
        if ("mentionable" in body) role.mentionable = !!body.mentionable;
        if (icon !== undefined) role.icon = icon;
        if ("unicode_emoji" in body) role.unicode_emoji = body.unicode_emoji || null;
      });
      updated(role);
      return json(role);
    }
    if (method === "DELETE" && part === undefined) {
      if (role.id === GUILD || role.managed) return refused();
      changeMembers(() => {
        serverRoles.splice(serverRoles.indexOf(role), 1);
        for (const [user, roles] of memberRoles) {
          if (roles.includes(role.id)) {
            memberRoles.set(user, roles.filter((known) => known !== role.id));
            memberUpdated(userById.get(user)!);
          }
        }
      });
      dispatch("GUILD_ROLE_DELETE", { guild_id: GUILD, role_id: role.id });
      return empty();
    }
  }

  // Members in Server Settings: POST /guilds/{id}/members-search finds
// "Server"'s members by `and_query.usernames` (a prefix of the username,
// global name or nickname), `user_id`, `guild_joined_at`, `role_ids`,
// `join_source_type`, `source_invite_code`, `did_rejoin` and `is_pending`, and those with any of
// `or_query.safety_signals`, in Discord's `sort`,
// `limit` at a time `after` a member's join time and id, with how each
// joined, as any of Manage Server, Kick, Ban, Timeout, Manage Roles and
// Manage Nicknames allows. POST /_control/members with `{"count": n}`
// adds n members who joined by invite, 0 taking them away again, and
// `{"indexing": true}` has the next search answer 202 while Discord
// "indexes" the server.
  if ((m = path.match(/^\/guilds\/(\d+)\/members-search$/)) && method === "POST") {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (![1, 2, 5, 27, 28, 40].some((bit) => aliceMay(bit))) {
      return json({ message: "Missing Permissions", code: 50013 }, 403);
    }
    if (membersIndexing) {
      setMembersIndexing(false);
      return json({ message: "Index not yet available. Try this again later", code: 110000, documents_indexed: 0, retry_after: 0.2 }, 202);
    }
    const body: any = await req.json().catch(() => ({}));
    const and = body.and_query ?? {};
    const names: string[] = (and.usernames?.or_query ?? []).map((name: string) => name.toLowerCase());
    const ids: string[] = and.user_id?.or_query ?? [];
    const roles: string[] = and.role_ids?.or_query ?? [];
    const sources: number[] = and.join_source_type?.or_query ?? [];
    const codes: string[] = and.source_invite_code?.or_query ?? [];
    const signals = (body.or_query ?? {}).safety_signals;
    const within = (value: number | bigint, range: any) =>
      (range?.gte === undefined || BigInt(value) >= BigInt(range.gte)) && (range?.lte === undefined || BigInt(value) <= BigInt(range.lte));
    const found = searchable().filter(({ user, joined, source }) => {
      if (!within(BigInt(user.id), and.user_id?.range) || !within(joined, and.guild_joined_at?.range)) return false;
      if (roles.length && !roles.some((role) => memberRoles.get(user.id)?.includes(role))) return false;
      if (sources.length && !sources.includes(source[0])) return false;
      // Dave left once and came back; everyone passed the verification.
      if (and.did_rejoin !== undefined && and.did_rejoin !== (user.id === users.dave.id)) return false;
      if (and.is_pending === true) return false;
      if (codes.length && !codes.includes(source[1] ?? "")) return false;
      if (signals) {
        const dms = user.id === users.carol.id ? Date.now() - 3_600_000 : 0;
        const timeout = Date.parse(timeouts.get(user.id) ?? "") || 0;
        const shown = (signals.unusual_dm_activity_until && within(dms, signals.unusual_dm_activity_until.range))
          || (signals.communication_disabled_until && within(timeout, signals.communication_disabled_until.range));
        if (!shown) return false;
      }
      const named = [user.username, user.global_name, memberNicks.get(user.id)]
        .some((name) => name && names.some((prefix) => name.toLowerCase().startsWith(prefix)));
      // Both, as `and_query` has it, each any of its terms.
      return (names.length === 0 || named) && (ids.length === 0 || ids.includes(user.id));
    });
    const sort = Number(body.sort) || 1;
    const order = (a: { user: User; joined: number }, b: { user: User; joined: number }) => {
      const byId = BigInt(a.user.id) < BigInt(b.user.id) ? -1 : BigInt(a.user.id) > BigInt(b.user.id) ? 1 : 0;
      const byJoin = a.joined - b.joined || byId;
      return sort === 2 ? byJoin : sort === 3 ? -byId : sort === 4 ? byId : -byJoin;
    };
    found.sort(order);
    const after = body.after
      ? { user: { id: String(body.after.user_id) } as User, joined: Number(body.after.guild_joined_at) }
      : null;
    const limit = Math.min(Math.max(Number(body.limit) || 25, 1), 1000);
    const page = found.filter((one) => !after || order(one, after) > 0).slice(0, limit);
    return json({
      guild_id: GUILD,
      members: page.map(({ user, joined, source }) => ({
        member: {
          ...member(user),
          joined_at: iso(joined),
          unusual_dm_activity_until: user.id === users.carol.id ? iso(Date.now() - 3_600_000) : null,
        },
        join_source_type: source[0],
        source_invite_code: source[1],
        inviter_id: null,
        integration_type: null,
      })),
      page_result_count: page.length,
      total_result_count: found.length,
    });
  }

  // Invites in Server Settings: GET /guilds/{id}/invites lists "Server"'s
  // invites, Bob's and Carol's and those Alice made, and DELETE
  // /invites/{code} revokes one, sending INVITE_DELETE, both with Manage
  // Server. PUT /guilds/{id}/incident-actions pauses invites and DMs until
  // a time, or resumes them, sending GUILD_UPDATE with `incidents_data`.
  if ((m = path.match(/^\/guilds\/(\d+)\/invites$/)) && method === "GET") {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (!aliceMay(5)) return json({ message: "Missing Permissions", code: 50013 }, 403);
    return json(serverInvites());
  }
  if ((m = path.match(/^\/invites\/([\w-]+)$/)) && method === "DELETE") {
    const code = m[1]!;
    const listed = serverInvites().find((invite: any) => invite.code === code) as any;
    if (!listed) return notFound("Unknown Invite", 10006);
    if (!aliceMay(5)) return json({ message: "Missing Permissions", code: 50013 }, 403);
    revokedInvites.add(code);
    logAudit(42, null, { changes: [{ key: "code", old_value: code }] });
    dispatch("INVITE_DELETE", { channel_id: listed.channel.id, guild_id: GUILD, code });
    return json(listed);
  }
  if ((m = path.match(/^\/guilds\/(\d+)\/incident-actions$/)) && method === "PUT") {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (!aliceMay(5)) return json({ message: "Missing Permissions", code: 50013 }, 403);
    const body: any = await req.json().catch(() => ({}));
    const until = (value: unknown) => (typeof value === "string" && !Number.isNaN(Date.parse(value)) ? value : null);
    serverSettings.invites_disabled_until = until(body.invites_disabled_until);
    serverSettings.dms_disabled_until = until(body.dms_disabled_until);
    const { properties } = guild();
    dispatch("GUILD_UPDATE", { ...properties, roles: serverRoles, emojis: guild().emojis });
    return json(incidents() ?? {});
  }

  // Server onboarding prompts and Alice's answer to the rules form.
  if ((m = path.match(/^\/guilds\/(\d+)\/onboarding$/)) && method === "GET") {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    return json({
      guild_id: GUILD,
      enabled: true,
      default_channel_ids: [GENERAL],
      prompts: [
        {
          id: "9001",
          type: 0,
          title: "Which system do you use?",
          single_select: false,
          required: false,
          in_onboarding: true,
          options: [
            { id: "9011", title: "Windows", description: "", emoji: { id: null, name: "🪟" }, role_ids: [], channel_ids: [] },
            { id: "9012", title: "Linux", description: "", emoji: { id: null, name: "🐧" }, role_ids: [], channel_ids: [] },
          ],
        },
      ],
    });
  }
  if ((m = path.match(/^\/guilds\/(\d+)\/onboarding-responses$/)) && (method === "POST" || method === "PUT")) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    const body: any = await req.json().catch(() => ({}));
    onboardingResponses.push({ method, ...body });
    dispatch("GUILD_MEMBER_UPDATE", {
      guild_id: GUILD,
      user: users.alice,
      roles: [...(memberRoles.get(ALICE) ?? [])],
      pending: false,
      flags: 2,
    });
    return json({
      guild_id: GUILD,
      onboarding_responses: body.onboarding_responses ?? [],
      onboarding_prompts_seen: body.onboarding_prompts_seen ?? {},
      onboarding_responses_seen: body.onboarding_responses_seen ?? {},
    });
  }
  if ((m = path.match(/^\/guilds\/(\d+)\/requests\/@me$/)) && method === "PUT") {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    const body: any = await req.json().catch(() => ({}));
    memberVerifications.push(body);
    dispatch("GUILD_MEMBER_UPDATE", {
      guild_id: GUILD,
      user: users.alice,
      roles: [...(memberRoles.get(ALICE) ?? [])],
      pending: false,
      flags: 2,
    });
    return json({ guild_id: GUILD, application_status: "APPROVED" });
  }

  return null;
}
