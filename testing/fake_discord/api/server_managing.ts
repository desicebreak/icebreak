// Server Settings' AutoMod, Access and Server Template, each with Manage
// Server; see "Managing a server" in testing/fake_discord.ts.
import { ALICE, GUILD } from "../base/config.ts";
import { users } from "../base/users.ts";
import { iso } from "../base/ids.ts";
import { wireUser } from "../base/looks.ts";
import { empty, json, notFound } from "../base/http.ts";
import { logAudit } from "../chat/members.ts";
import { dispatch } from "../gateway/gateway.ts";
import { mfa, serverSettings } from "../guild/guild.ts";
import { guild } from "../guild/guild_wire.ts";
import { managing, type AutoModRule } from "../guild/managing.ts";
import { aliceMay, serverRoles } from "../guild/permissions.ts";
import { nextId } from "../chat/messages.ts";

const invalid = (field: string, code: string, message: string) =>
  json({ message: "Invalid Form Body", code: 50035, errors: { [field]: { _errors: [{ code, message }] } } }, 400);

/** How many rules of each kind a server may have. */
const MOST: Record<number, number> = { 1: 6, 3: 1, 4: 1, 5: 1, 6: 1 };

const list = (value: unknown, most: number, longest = Infinity) =>
  value === undefined || (Array.isArray(value) && value.length <= most && value.every((item) => String(item).length >= 1 && String(item).length <= longest));

/** Why Discord refuses a rule, as far as its documented limits go. */
function refusal(rule: AutoModRule): Response | null {
  const about: any = rule.trigger_metadata;
  const [type, actions] = [rule.trigger_type, rule.actions];
  if (typeof rule.name !== "string" || !rule.name) return invalid("name", "BASE_TYPE_REQUIRED", "This field is required");
  if (!Array.isArray(actions) || actions.length === 0) return invalid("actions", "BASE_TYPE_REQUIRED", "This field is required");
  if (!list(about.keyword_filter, 1000, 60) || !list(about.regex_patterns, 10, 260) || !list(about.allow_list, type === 4 ? 1000 : 100, 60)) {
    return invalid("trigger_metadata", "BASE_TYPE_BAD_LENGTH", "Too many or too long.");
  }
  if (type === 1 && !about.keyword_filter?.length && !about.regex_patterns?.length) {
    return invalid("trigger_metadata", "BASE_TYPE_REQUIRED", "This field is required");
  }
  if (type === 5 && !(about.mention_total_limit >= 1 && about.mention_total_limit <= 50)) {
    return invalid("trigger_metadata", "NUMBER_TYPE_MAX", "int value should be between 1 and 50.");
  }
  if (!list(rule.exempt_roles, 20) || !list(rule.exempt_channels, 50)) return invalid("exempt_roles", "BASE_TYPE_MAX_LENGTH", "Too many.");
  for (const action of actions) {
    if (action.type === 2 && !guild().channels.some((channel: any) => channel.id === action.metadata?.channel_id)) {
      return invalid("actions", "CHANNEL_INVALID", "Unknown channel");
    }
    if (action.type === 3) {
      const seconds = Number(action.metadata?.duration_seconds);
      if (![1, 5].includes(type) || !(seconds > 0 && seconds <= 2419200)) return invalid("actions", "AUTO_MODERATION_INVALID_ACTION", "Invalid action");
      if (!aliceMay(40)) return json({ message: "Missing Permissions", code: 50013 }, 403);
    }
  }
  return null;
}

/** "Server"'s template, as Discord's guild template object. */
function template() {
  const kept = managing.template!;
  return {
    ...kept, creator_id: ALICE, creator: wireUser(users.alice), source_guild_id: GUILD,
    serialized_source_guild: { name: serverSettings.name, description: serverSettings.description, channels: [], roles: [] },
  };
}

export async function serverManagingRoutes(req: Request, path: string, _origin: string, _url: URL, method: string): Promise<Response | null> {
  const m = path.match(/^\/guilds\/(\d+)\/(auto-moderation\/rules|member-verification|discovery-requirements|templates)(?:\/([\w-]+))?$/);
  if (!m) return null;
  const [, server, what, which] = m;
  // The rules form is for members; changing it isn't.
  const reads = what === "member-verification" && method === "GET";
  if (server !== GUILD) return notFound("Unknown Guild", 10004);
  if (!reads && !aliceMay(5)) return json({ message: "Missing Permissions", code: 50013 }, 403);
  const body: any = method === "GET" || method === "DELETE" ? {} : await req.json().catch(() => ({}));

  if (what === "auto-moderation/rules") {
    const at = managing.rules.findIndex((rule) => rule.id === which);
    if (which !== undefined && at < 0) return notFound("Unknown Auto Moderation Rule", 10066);
    if (method === "GET") return json(which === undefined ? managing.rules : managing.rules[at]);
    if (method === "DELETE" && which !== undefined) {
      const [rule] = managing.rules.splice(at, 1);
      logAudit(142, which, { changes: [{ key: "name", old_value: rule!.name }] });
      return empty();
    }
    if (method === "POST" && which === undefined) {
      if (managing.rules.filter((rule) => rule.trigger_type === body.trigger_type).length >= (MOST[body.trigger_type] ?? 0)) {
        return invalid("trigger_type", "AUTO_MODERATION_MAX_RULES_OF_TYPE_EXCEEDED", "Maximum number of rules of this type exceeded");
      }
      const rule: AutoModRule = {
        id: nextId(Date.now()), guild_id: GUILD, creator_id: ALICE, name: body.name, event_type: body.event_type,
        trigger_type: body.trigger_type, trigger_metadata: body.trigger_metadata ?? {}, actions: body.actions,
        enabled: body.enabled === true, exempt_roles: body.exempt_roles ?? [], exempt_channels: body.exempt_channels ?? [],
      };
      const refused = refusal(rule);
      if (refused) return refused;
      managing.rules.push(rule);
      logAudit(140, rule.id, { changes: [{ key: "name", new_value: rule.name }] });
      return json(rule);
    }
    if (method === "PATCH" && which !== undefined) {
      const { id: _, trigger_type: __, guild_id: ___, ...changes } = body;
      const rule = { ...managing.rules[at]!, ...changes };
      const refused = refusal(rule);
      if (refused) return refused;
      managing.rules[at] = rule;
      logAudit(141, which, { changes: [{ key: "name", new_value: rule.name }] });
      return json(rule);
    }
  }

  if (what === "member-verification" && which === undefined) {
    if (method === "GET") return json(managing.form);
    if (method === "PATCH") {
      const fields = body.form_fields ?? managing.form.form_fields;
      if (!list(fields, 5)) return invalid("form_fields", "BASE_TYPE_MAX_LENGTH", "Must be 5 or fewer in length.");
      for (const field of fields) {
        if (field.field_type === "TERMS" && !(field.values?.length >= 1 && list(field.values, 16, 300))) {
          return invalid("form_fields", "BASE_TYPE_BAD_LENGTH", "Must be between 1 and 16 in length.");
        }
        if (field.field_type !== "TERMS" && !serverSettings.features.includes("MEMBER_VERIFICATION_MANUAL_APPROVAL")) {
          return invalid("form_fields", "GUILD_FEATURE_REQUIRED", "This server needs manual approval for that.");
        }
      }
      managing.form = { ...managing.form, form_fields: fields, version: iso(Date.now()) };
      if ("description" in body) managing.form.description = body.description;
      if (typeof body.enabled === "boolean") {
        const gate = "MEMBER_VERIFICATION_GATE_ENABLED";
        serverSettings.features = serverSettings.features.filter((known) => known !== gate);
        if (body.enabled) serverSettings.features.push(gate);
        dispatch("GUILD_UPDATE", { ...guild().properties, roles: serverRoles, emojis: guild().emojis });
      }
      return json(managing.form);
    }
  }

  if (what === "discovery-requirements" && method === "GET") {
    const [safe, rules] = [true, serverSettings.rules_channel_id !== null];
    return json({
      guild_id: GUILD, safe_environment: safe, healthy: false, health_score_pending: true, size: false, nsfw_properties: {},
      protected: mfa.on, sufficient: false, sufficient_without_grace_period: false, valid_rules_channel: rules,
      retention_healthy: false, engagement_healthy: false, age: true, minimum_age: 56, minimum_size: 1000,
      health_score: {}, grace_period_end_date: null,
    });
  }

  if (what === "templates") {
    if (which !== undefined && managing.template?.code !== which) return notFound("Unknown Guild Template", 10057);
    const now = iso(Date.now());
    if (method === "GET" && which === undefined) return json(managing.template ? [template()] : []);
    if (method === "POST" && which === undefined) {
      if (managing.template) return json({ message: "A server can only have a single template.", code: 30031 }, 400);
      if (typeof body.name !== "string" || body.name.length < 1 || body.name.length > 100) return invalid("name", "BASE_TYPE_BAD_LENGTH", "Must be between 1 and 100 in length.");
      if (String(body.description ?? "").length > 120) return invalid("description", "BASE_TYPE_MAX_LENGTH", "Must be 120 or fewer in length.");
      managing.template = {
        code: "hgM48av5Q69A", name: body.name, description: body.description ?? null, usage_count: 0, created_at: now, updated_at: now, is_dirty: null,
      };
      return json(template());
    }
    if (method === "PUT" && which !== undefined) {
      Object.assign(managing.template!, { updated_at: now, is_dirty: null });
      return json(template());
    }
    if (method === "DELETE" && which !== undefined) {
      const gone = template();
      managing.template = null;
      return json(gone);
    }
  }
  return null;
}
