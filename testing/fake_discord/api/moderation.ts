// Bans, the audit log, MFA, members and their roles.
import { ALICE, GUILD, nitro } from "../base/config.ts";
import { userById } from "../base/users.ts";
import { wireUser } from "../base/looks.ts";
import { empty, json, notFound } from "../base/http.ts";
import {
  auditEntries,
  auditLog,
  BANNED,
  bans,
  logAudit,
  member,
  memberNicks,
  memberRoles,
  removed,
  serverProfile,
  timeouts,
  voiceChanges,
  type AuditEntry,
} from "../chat/members.ts";
import { keepPicture, premiumRequired, tooLong } from "../chat/profiles.ts";
import { streamKey, voice } from "../voice/voice_state.ts";
import { dispatch } from "../gateway/gateway.ts";
import { aliceMay, rank, serverPermissions, serverRoles } from "../guild/permissions.ts";
import { mfa, serverSettings } from "../guild/guild.ts";
import { moved } from "../voice/rooms.ts";
import { endStream } from "../gateway/client_messages.ts";
import { guild } from "../guild/guild_wire.ts";
import { changeMembers, memberUpdated } from "../guild/member_list.ts";

export async function moderationRoutes(req: Request, path: string, origin: string, url: URL, method: string, login: string | null, where: () => string | undefined): Promise<Response | null> {
  let m: RegExpMatchArray | null;

  // Bans in Server Settings: the list, its search, and lifting one; see
  // "Server members" above.
  if ((m = path.match(/^\/guilds\/(\d+)\/bans(?:\/(search|\d+))?$/)) && (method === "GET" || method === "DELETE")) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    const refused = () => json({ message: "Missing Permissions", code: 50013 }, 403);
    const which = m[2];
    if (method === "DELETE" && which !== undefined && which !== "search") {
      if (!aliceMay(2)) return refused();
      const ban = bans.get(which);
      if (!ban) return notFound("Unknown Ban", 10026);
      bans.delete(which);
      logAudit(23, which);
      dispatch("GUILD_BAN_REMOVE", { guild_id: GUILD, user: ban.user });
      return empty();
    }
    if (method !== "GET" || (which !== undefined && which !== "search")) return notFound("Unknown Ban", 10026);
    if (!aliceMay(2) && !aliceMay(7)) return refused();
    const query = url.searchParams;
    const limit = Math.min(Number(query.get("limit") ?? 1000) || 1000, which === "search" ? 10 : 1000);
    const byId = (a: string, b: string) => (BigInt(a) < BigInt(b) ? -1 : BigInt(a) > BigInt(b) ? 1 : 0);
    let found = [...bans.values()].sort((a, b) => byId(a.user.id, b.user.id));
    if (which === "search") {
      const name = (query.get("query") ?? "").toLowerCase();
      const ids = query.getAll("user_ids");
      found = found.filter(({ user }) =>
        ids.includes(user.id) ||
        (name !== "" && (user.username.toLowerCase().startsWith(name) || (user.global_name ?? "").toLowerCase().startsWith(name))));
    } else {
      const after = query.get("after");
      if (after) found = found.filter(({ user }) => byId(user.id, after) > 0);
    }
    return json(found.slice(0, limit));
  }

  // Audit Log in Server Settings, newest first; see "auditEntries".
  if (method === "GET" && (m = path.match(/^\/guilds\/(\d+)\/audit-logs$/))) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (!aliceMay(7)) return json({ message: "Missing Permissions", code: 50013 }, 403);
    const query = url.searchParams;
    const limit = Math.min(Math.max(Number(query.get("limit") ?? 50) || 50, 1), 100);
    const before = query.get("before");
    const user = query.get("user_id");
    const action = query.get("action_type");
    const target = query.get("target_id");
    const found = auditEntries
      .filter((entry) => before === null || BigInt(entry.id) < BigInt(before))
      .filter((entry) => user === null || entry.user_id === user)
      .filter((entry) => action === null || entry.action_type === Number(action))
      .filter((entry) => target === null || entry.target_id === target)
      .reverse()
      .slice(0, limit);
    const named = new Set(found.flatMap((entry) => [entry.user_id, entry.target_id]));
    const known = [...userById.values(), ...BANNED].filter((who) => named.has(who.id));
    return json({
      audit_log_entries: found.map((entry) => ({ changes: [], options: {}, reason: null, ...entry })),
      users: known.map(wireUser),
      integrations: [], webhooks: [], guild_scheduled_events: [], threads: [],
      application_commands: [], auto_moderation_rules: [],
    });
  }

  // Safety Setup: whether moderators need 2FA, which only the owner may
  // change, with 2FA on.
  if (method === "POST" && (m = path.match(/^\/guilds\/(\d+)\/mfa$/))) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (serverSettings.owner !== ALICE || !serverSettings.alice_mfa) {
      return json({ message: "Missing Permissions", code: 50013 }, 403);
    }
    const body: any = await req.json().catch(() => ({}));
    if (![0, 1].includes(body.level)) {
      return json({ message: "Invalid Form Body", code: 50035, errors: { level: { _errors: [{ code: "BASE_TYPE_CHOICES", message: "Value must be one of {0, 1}." }] } } }, 400);
    }
    if (mfa.on !== (body.level === 1)) {
      logAudit(1, GUILD, { changes: [{ key: "mfa_level", old_value: mfa.on ? 1 : 0, new_value: body.level }] });
    }
    mfa.on = body.level === 1;
    const { properties } = guild();
    dispatch("GUILD_UPDATE", { ...properties, roles: serverRoles, emojis: guild().emojis });
    return json({ level: body.level });
  }

  // A member's menu in "Server": nicknames, roles, timeouts, kicks and
  // bans, as far as Alice's roles allow; see "Server members" above.
  if ((m = path.match(/^\/guilds\/(\d+)\/(members|bans)\/(\d+|@me)(?:\/roles\/(\d+))?$/))) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    const [kind, who, role] = [m[2]!, m[3]!, m[4]];
    const user = userById.get(who === "@me" ? ALICE : who);
    if (!user || (removed.has(user.id) && kind === "members")) return notFound("Unknown Member", 10007);
    const refused = () => json({ message: "Missing Permissions", code: 50013 }, 403);
    const header = req.headers.get("x-audit-log-reason");
    const audit = (action: string, changes?: AuditEntry["changes"]) => {
      const reason = header === null ? null : decodeURIComponent(header);
      auditLog.push({ action, user: user.id, reason });
      const type = { kick: 20, ban: 22, timeout: 24, "timeout-removed": 24 }[action] ?? 24;
      logAudit(type, user.id, { ...(reason ? { reason } : {}), ...(changes ? { changes } : {}) });
    };
    if (kind === "members" && role !== undefined && (method === "PUT" || method === "DELETE")) {
      const known = serverRoles.find((found) => found.id === role);
      if (!known) return notFound("Unknown Role", 10011);
      // Below her highest role, and not @everyone or a managed one.
      if (!aliceMay(28) || known.id === GUILD || known.managed || known.position >= rank(ALICE)) return refused();
      changeMembers(() => {
        const roles = (memberRoles.get(user.id) ?? []).filter((held) => held !== role);
        memberRoles.set(user.id, method === "PUT" ? [...roles, role] : roles);
        memberUpdated(user);
      });
      return empty();
    }
    if (kind === "members" && role === undefined && method === "PATCH") {
      const body: any = await req.json().catch(() => ({}));
      // All of a member's roles at once, as Manage Members' remove sends
      // them: each given or taken must be one Alice may.
      if (Array.isArray(body.roles)) {
        const wanted: string[] = body.roles.map(String);
        const had = memberRoles.get(user.id) ?? [];
        const changed = [...wanted.filter((id) => !had.includes(id)), ...had.filter((id) => !wanted.includes(id))];
        const may = (id: string) => {
          const known = serverRoles.find((found) => found.id === id);
          return known && known.id !== GUILD && !known.managed && known.position < rank(ALICE);
        };
        if (!aliceMay(28) || !changed.every(may)) return refused();
        changeMembers(() => {
          memberRoles.set(user.id, wanted);
          memberUpdated(user);
        });
        return json(member(user));
      }
      if ("nick" in body && !(who === "@me" ? aliceMay(26) : aliceMay(27, user.id))) return refused();
      if ("nick" in body && (body.nick ?? "").length > 32) return tooLong("nick", 32);
      let avatar: string | null | undefined;
      if (who === "@me" && "avatar" in body) {
        if (body.avatar !== null && !nitro) return premiumRequired("avatar");
        const kept = body.avatar === null ? { hash: null } : keepPicture(body.avatar);
        if ("error" in kept) return json({ message: "Invalid Form Body", code: 50035, errors: { avatar: { _errors: [{ code: "IMAGE_INVALID", message: kept.error }] } } }, 400);
        avatar = kept.hash;
      }
      // Muting, deafening and moving need only the permission, not rank,
      // and someone in the server's voice; a null channel disconnects.
      const inVoice = voice.get(user.id)?.guild === GUILD ? voice.get(user.id) : undefined;
      const voiceFields = ["mute", "deaf", "channel_id"].filter((field) => field in body);
      if (voiceFields.length) {
        if (("mute" in body && !aliceMay(22)) || ("deaf" in body && !aliceMay(23)) || ("channel_id" in body && !aliceMay(24))) return refused();
        if (!inVoice) return json({ message: "Target user is not connected to voice.", code: 40032 }, 400);
        const to = body.channel_id;
        if (to && !guild().channels.some((channel) => channel.id === to && channel.type === 2)) {
          return json({ message: "Invalid Form Body", code: 50035 }, 400);
        }
        const before = { ...inVoice };
        if ("channel_id" in body && to !== inVoice.channel) endStream(streamKey(GUILD, inVoice.channel, user.id), "user_requested");
        if ("mute" in body) inVoice.mute = !!body.mute;
        if ("deaf" in body) inVoice.deaf = !!body.deaf;
        if ("channel_id" in body) {
          if (to) inVoice.channel = to;
          else voice.delete(user.id);
        }
        moved(user.id, before, origin);
        voiceChanges.push({ user: user.id, ...Object.fromEntries(voiceFields.map((field) => [field, body[field]])) });
      }
      if ("communication_disabled_until" in body) {
        const until = body.communication_disabled_until;
        const admin = (serverPermissions(user.id) & (1n << 3n)) !== 0n;
        if (!aliceMay(40, user.id) || admin) return refused();
        if (until !== null && Date.parse(until) > Date.now() + 28 * 86_400_000) {
          return json({ message: "Invalid Form Body", code: 50035 }, 400);
        }
      }
      changeMembers(() => {
        if ("nick" in body) {
          if (body.nick) memberNicks.set(user.id, body.nick);
          else memberNicks.delete(user.id);
        }
        if (avatar !== undefined) serverProfile(user.id).avatar = avatar;
        if ("communication_disabled_until" in body) {
          const until = body.communication_disabled_until;
          const was = timeouts.get(user.id) ?? null;
          if (until === null) timeouts.delete(user.id);
          else timeouts.set(user.id, until);
          audit(until === null ? "timeout-removed" : "timeout", [
            { key: "communication_disabled_until", old_value: was, new_value: until },
          ]);
        }
        memberUpdated(user);
      });
      return json({ ...member(user), guild_id: undefined });
    }
    const removing = (kind === "members" && role === undefined && method === "DELETE") || (kind === "bans" && method === "PUT");
    if (removing) {
      if (!aliceMay(kind === "bans" ? 2 : 1, user.id)) return refused();
      const body: any = kind === "bans" ? await req.json().catch(() => ({})) : {};
      audit(kind === "bans" ? "ban" : "kick");
      if (kind === "bans") bans.set(user.id, { user: wireUser(user), reason: header === null ? null : decodeURIComponent(header) });
      changeMembers(() => {
        removed.add(user.id);
        if (kind === "bans") {
          dispatch("GUILD_BAN_ADD", { guild_id: GUILD, user: wireUser(user), delete_message_secs: Number(body.delete_message_seconds ?? 0) });
        }
        dispatch("GUILD_MEMBER_REMOVE", { guild_id: GUILD, user: wireUser(user) });
      });
      return empty();
    }
  }

  return null;
}
