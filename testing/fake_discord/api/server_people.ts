// What Members and Integrations in Server Settings do beyond listing: bulk
// bans, pruning, webhooks, integrations and command permissions.
import { ALICE, GUILD } from "../base/config.ts";
import { userById, users } from "../base/users.ts";
import { snowflake } from "../base/ids.ts";
import { wireUser } from "../base/looks.ts";
import { empty, json, notFound } from "../base/http.ts";
import { bans, logAudit, memberRoles, removed } from "../chat/members.ts";
import { connections } from "../chat/request_logs.ts";
import { guildChannels } from "../guild/channel_list.ts";
import { dispatch } from "../gateway/gateway.ts";
import { extraMembers, heldForMfa, mfa, searchable, serverSettings } from "../guild/guild.ts";
import { commandPermissions, integrations, webhooks } from "../guild/integrations.ts";
import { changeMembers } from "../guild/member_list.ts";
import { aliceMay } from "../guild/permissions.ts";

const refused = () => json({ message: "Missing Permissions", code: 50013 }, 403);

/** Takes members out of "Server", telling who watches. */
function leave(ids: string[]) {
  changeMembers(() => {
    for (const id of ids) {
      const extra = extraMembers.findIndex((user) => user.id === id);
      const user = extra >= 0 ? extraMembers.splice(extra, 1)[0]! : userById.get(id);
      if (!user) continue;
      if (extra < 0) removed.add(id);
      dispatch("GUILD_MEMBER_REMOVE", { guild_id: GUILD, user: wireUser(user) });
    }
  });
}

export async function serverPeopleRoutes(req: Request, path: string, _origin: string, url: URL, method: string): Promise<Response | null> {
  let m: RegExpMatchArray | null;

  // GET /guilds/{id}/prune counts those a prune would kick, and POST kicks
  // them: of the members POST /_control/members added, member_1, member_4 and
  // so on were last seen a day ago, member_2's third a week and the rest a
  // month, and no one goes who holds a role outside `include_roles`.
  if ((m = path.match(/^\/guilds\/(\d+)\/prune$/)) && (method === "GET" || method === "POST")) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    const strict = serverSettings.features.includes("PRUNE_REQUIRES_ADMIN");
    if (!aliceMay(3) && (strict || !aliceMay(5) || !aliceMay(1))) return refused();
    const body: any = method === "POST" ? await req.json().catch(() => ({})) : {};
    const days = Number(body.days ?? url.searchParams.get("days") ?? 7);
    const roles: string[] = body.include_roles ?? url.searchParams.getAll("include_roles");
    if (!(days >= 1 && days <= 30)) {
      return json({ message: "Invalid Form Body", code: 50035, errors: { days: { _errors: [{ code: "NUMBER_TYPE_MAX", message: "Must be between 1 and 30." }] } } }, 400);
    }
    const gone = extraMembers
      .filter((user) => [1, 7, 30][(Number(user.username.split("_")[1]) - 1) % 3]! >= days && (memberRoles.get(user.id) ?? []).every((role) => roles.includes(role)))
      .map((user) => user.id);
    if (method === "GET") return json({ pruned: gone.length });
    logAudit(21, null, { options: { delete_member_days: String(days), members_removed: String(gone.length) } });
    leave(gone);
    return json({ pruned: body.compute_prune_count === false ? null : gone.length });
  }

  // POST /guilds/{id}/bulk-ban/v2 bans up to 200 members with both Ban
  // Members and Manage Server, leaving those Alice doesn't outrank.
  if ((m = path.match(/^\/guilds\/(\d+)\/bulk-ban\/v2$/)) && method === "POST") {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (mfa.on) {
      const held = heldForMfa(req);
      if (held) return held;
    }
    if (!aliceMay(2) || !aliceMay(5)) return refused();
    const body: any = await req.json().catch(() => ({}));
    const ids: string[] = Array.isArray(body.user_ids) ? body.user_ids.map(String) : [];
    if (ids.length === 0 || ids.length > 200) {
      return json({ message: "Invalid Form Body", code: 50035, errors: { user_ids: { _errors: [{ code: "BASE_TYPE_BAD_LENGTH", message: "Must be between 1 and 200 in length." }] } } }, 400);
    }
    const listed = new Set(searchable().map(({ user }) => user.id));
    const gone = ids.filter((id) => id !== ALICE && listed.has(id) && (extraMembers.some((user) => user.id === id) || aliceMay(2, id)));
    if (gone.length === 0) return json({ message: "Failed to ban users", code: 500000 }, 400);
    const header = req.headers.get("x-audit-log-reason");
    const reason = header === null ? null : decodeURIComponent(header);
    for (const id of gone) {
      const user = extraMembers.find((user) => user.id === id) ?? userById.get(id)!;
      bans.set(id, { user: wireUser(user), reason });
      logAudit(22, id, reason ? { reason } : {});
      dispatch("GUILD_BAN_ADD", { guild_id: GUILD, user: wireUser(user), delete_message_secs: Number(body.delete_message_seconds ?? 0) });
    }
    leave(gone);
    return empty();
  }

  // Webhooks, with Manage Webhooks: the server's, making one in a text
  // channel, renaming or moving one, and deleting one.
  if ((m = path.match(/^\/guilds\/(\d+)\/webhooks$/)) && method === "GET") {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    return aliceMay(29) ? json(webhooks) : refused();
  }
  const text = (id: unknown) => guildChannels().some((channel: any) => channel.id === id && [0, 5].includes(channel.type));
  const named = (name: unknown) => typeof name === "string" && name.trim().length >= 1 && name.length <= 80;
  const invalid = (field: string, message: string) =>
    json({ message: "Invalid Form Body", code: 50035, errors: { [field]: { _errors: [{ code: "BASE_TYPE_BAD_LENGTH", message }] } } }, 400);
  if ((m = path.match(/^\/channels\/(\d+)\/webhooks$/)) && method === "POST" && text(m[1])) {
    if (!aliceMay(29)) return refused();
    const body: any = await req.json().catch(() => ({}));
    if (!named(body.name)) return invalid("name", "Must be between 1 and 80 in length.");
    const id = snowflake(Date.now(), webhooks.length);
    const webhook = {
      id, type: 1, guild_id: GUILD, channel_id: m[1]!, name: body.name.trim(), avatar: body.avatar ? "c0ffee" : null,
      token: `token-${id}`, application_id: null, user: wireUser(users.alice),
    };
    webhooks.push(webhook);
    logAudit(50, id, { changes: [{ key: "name", new_value: webhook.name }] });
    dispatch("WEBHOOKS_UPDATE", { guild_id: GUILD, channel_id: m[1] });
    return json(webhook);
  }
  if ((m = path.match(/^\/webhooks\/(\d+)$/)) && (method === "PATCH" || method === "DELETE")) {
    if (!aliceMay(29)) return refused();
    const at = webhooks.findIndex((webhook) => webhook.id === m![1]);
    if (at < 0) return notFound("Unknown Webhook", 10015);
    const webhook = webhooks[at];
    if (method === "DELETE") {
      webhooks.splice(at, 1);
      logAudit(52, webhook.id, { changes: [{ key: "name", old_value: webhook.name }] });
      dispatch("WEBHOOKS_UPDATE", { guild_id: GUILD, channel_id: webhook.channel_id });
      return empty();
    }
    const body: any = await req.json().catch(() => ({}));
    if ("name" in body && !named(body.name)) return invalid("name", "Must be between 1 and 80 in length.");
    if (body.avatar && !/^data:image\/(png|jpeg|gif|webp);base64,/.test(body.avatar)) return invalid("avatar", "Invalid image data.");
    if ("channel_id" in body && !text(body.channel_id)) return notFound("Unknown Channel", 10003);
    if ("name" in body) webhook.name = body.name.trim();
    if ("channel_id" in body) webhook.channel_id = body.channel_id;
    if ("avatar" in body) webhook.avatar = body.avatar ? "c0ffee" : null;
    logAudit(51, webhook.id, { changes: [] });
    dispatch("WEBHOOKS_UPDATE", { guild_id: GUILD, channel_id: webhook.channel_id });
    return json(webhook);
  }

  // Integrations, with Manage Server: the list, and removing one.
  if ((m = path.match(/^\/guilds\/(\d+)\/integrations(?:\/(\d+))?$/)) && (method === "GET" || method === "DELETE")) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (!aliceMay(5)) return refused();
    if (method === "GET") return m[2] === undefined ? json(integrations) : notFound("Unknown Integration", 10005);
    const at = integrations.findIndex((integration) => integration.id === m![2]);
    if (at < 0) return notFound("Unknown Integration", 10005);
    const [gone] = integrations.splice(at, 1);
    logAudit(82, gone.id, { changes: [{ key: "name", old_value: gone.name }] });
    dispatch("INTEGRATION_DELETE", { guild_id: GUILD, id: gone.id, application_id: gone.application?.id });
    dispatch("GUILD_INTEGRATIONS_UPDATE", { guild_id: GUILD });
    return empty();
  }

  // Twitch and YouTube: POST connects one of Alice's linked accounts, POST
  // .../sync counts the subscribers again, and PATCH changes what becomes
  // of them.
  if ((m = path.match(/^\/guilds\/(\d+)\/integrations$/)) && method === "POST") {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (!aliceMay(5)) return refused();
    const body: any = await req.json().catch(() => ({}));
    const linked = connections.find((one) => one.type === body.type && one.id === body.id && ["twitch", "youtube"].includes(one.type));
    if (!linked || integrations.some((one) => one.type === linked.type && one.account.id === linked.id)) return notFound("Unknown Integration", 10005);
    const made = {
      id: snowflake(Date.now(), integrations.length), name: linked.name, type: linked.type, enabled: true,
      account: { id: linked.id, name: linked.name }, user: wireUser(users.alice), syncing: false, role_id: null,
      enable_emoticons: false, expire_behavior: 0, expire_grace_period: 7, synced_at: new Date().toISOString(),
      subscriber_count: 0, revoked: false,
    };
    integrations.push(made);
    logAudit(80, made.id, { changes: [{ key: "name", new_value: made.name }] });
    dispatch("INTEGRATION_CREATE", { ...made, guild_id: GUILD });
    dispatch("GUILD_INTEGRATIONS_UPDATE", { guild_id: GUILD });
    return empty();
  }
  if ((m = path.match(/^\/guilds\/(\d+)\/integrations\/(\d+)(\/sync)?$/)) && method === (m[3] ? "POST" : "PATCH")) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (!aliceMay(5)) return refused();
    const service = integrations.find((one) => one.id === m![2] && one.type !== "discord");
    if (!service) return notFound("Unknown Integration", 10005);
    if (m[3]) {
      service.synced_at = new Date().toISOString();
    } else {
      const body: any = await req.json().catch(() => ({}));
      if ("expire_behavior" in body && ![0, 1].includes(body.expire_behavior)) return invalid("expire_behavior", "Must be one of (0, 1).");
      if ("expire_grace_period" in body && ![1, 3, 7, 14, 30].includes(body.expire_grace_period)) return invalid("expire_grace_period", "Must be one of (1, 3, 7, 14, 30).");
      for (const field of ["expire_behavior", "expire_grace_period", "enable_emoticons"]) if (field in body) service[field] = body[field];
      logAudit(81, service.id, { changes: [] });
    }
    dispatch("INTEGRATION_UPDATE", { ...service, guild_id: GUILD });
    dispatch("GUILD_INTEGRATIONS_UPDATE", { guild_id: GUILD });
    return empty();
  }

  // Who may use an app's commands, with Manage Server and Manage Roles:
  // those that say, and replacing one's or, under the app's id, all.
  if ((m = path.match(/^\/applications\/(\d+)\/guilds\/(\d+)\/commands\/(?:(\d+)\/)?permissions$/)) && method === (m[3] ? "PUT" : "GET")) {
    const [, app, guild, command] = m;
    if (guild !== GUILD) return notFound("Unknown Guild", 10004);
    if (!integrations.some((one) => one.application?.id === app)) return notFound("Unknown Application", 10002);
    if (!aliceMay(5) || !aliceMay(28)) return refused();
    const wire = (id: string, permissions: any[]) => ({ id, application_id: app, guild_id: GUILD, permissions });
    if (!command) {
      return json([...commandPermissions].filter(([key]) => key.startsWith(`${app}/`)).map(([key, list]) => wire(key.split("/")[1]!, list)));
    }
    const body: any = await req.json().catch(() => ({}));
    const list = body.permissions;
    if (!Array.isArray(list) || list.length > 100 || !list.every((one) => /^\d+$/.test(one.id) && [1, 2, 3].includes(one.type) && typeof one.permission === "boolean")) {
      return invalid("permissions", "Invalid permissions.");
    }
    commandPermissions.set(`${app}/${command}`, list);
    logAudit(121, command, { options: { application_id: app } });
    dispatch("APPLICATION_COMMAND_PERMISSIONS_UPDATE", wire(command, list));
    return json(wire(command, list));
  }
  return null;
}
