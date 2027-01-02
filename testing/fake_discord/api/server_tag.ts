// A server's tag and custom invite link, as Server Settings changes them.
import { GUILD } from "../base/config.ts";
import { json, notFound } from "../base/http.ts";
import { dispatch } from "../gateway/gateway.ts";
import { serverSettings } from "../guild/guild.ts";
import { guild } from "../guild/guild_wire.ts";
import { aliceMay, serverRoles } from "../guild/permissions.ts";

const invalid = (field: string, code: string, message: string) =>
  json({ message: "Invalid Form Body", code: 50035, errors: { [field]: { _errors: [{ code, message }] } } }, 400);

/** The first badge of each pack, five in a row, and the feature it takes. */
const PACKS: [number, string][] = [
  [21, "GUILD_TAGS_BADGE_PACK_PETS"],
  [26, "GUILD_TAGS_BADGE_PACK_FLEX"],
  [31, "GUILD_TAGS_BADGE_PACK_PLANT"],
  [36, "GUILD_TAGS_BADGE_PACK_CREEPY_CRAWLIES"],
];

/** Takes the tag's fields of PATCH /guilds/{id}/profile, or refuses them. */
export function changeTag(body: any): Response | null {
  const fields = ["tag", "badge", "badge_color_primary", "badge_color_secondary"].filter((field) => field in body);
  if (fields.length === 0) return null;
  const has = (feature: string) => serverSettings.features.includes(feature);
  if (!has("GUILD_TAGS")) return invalid(fields[0]!, "GUILD_FEATURE_REQUIRED", "This server needs GUILD_TAGS for that.");
  if ("tag" in body && body.tag !== null && !/^[\p{L}\p{N}]{2,4}$/u.test(String(body.tag))) {
    return invalid("tag", "BASE_TYPE_BAD_LENGTH", "Must be between 2 and 4 in length.");
  }
  if ("badge" in body) {
    const pack = PACKS.find(([first]) => body.badge >= first && body.badge < first + 5);
    if (!Number.isInteger(body.badge) || body.badge < 0 || (body.badge > 9 && !pack)) {
      return invalid("badge", "BASE_TYPE_CHOICES", "Not a valid badge.");
    }
    if (pack && !has(pack[1])) return invalid("badge", "GUILD_FEATURE_REQUIRED", `This server needs ${pack[1]} for that.`);
  }
  for (const field of ["badge_color_primary", "badge_color_secondary"]) {
    if (field in body && !/^#[0-9a-f]{6}$/i.test(String(body[field]))) {
      return invalid(field, "STRING_TYPE_REGEX", "Not a hexadecimal color.");
    }
  }
  for (const field of fields) (serverSettings as any)[field] = body[field];
  const color = (field: string) => String(field).slice(1);
  serverSettings.badge_hash = `tag${serverSettings.badge}c${color(serverSettings.badge_color_primary)}${color(serverSettings.badge_color_secondary)}`;
  return null;
}

export async function serverTagRoutes(req: Request, path: string, origin: string, url: URL, method: string): Promise<Response | null> {
  const m = path.match(/^\/guilds\/(\d+)\/vanity-url$/);
  if (!m || (method !== "GET" && method !== "PATCH")) return null;
  if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
  if (!aliceMay(5)) return json({ message: "Missing Permissions", code: 50013 }, 403);
  const unlocked = serverSettings.premium_tier >= 3 || serverSettings.features.includes("VANITY_URL");
  if (method === "PATCH") {
    const code = ((await req.json().catch(() => ({}))) as any).code ?? null;
    if (code !== null) {
      if (!unlocked || !aliceMay(0)) return json({ message: "Missing Permissions", code: 50013 }, 403);
      if (!/^[a-z0-9-]{2,25}$/i.test(String(code))) return invalid("code", "BASE_TYPE_BAD_LENGTH", "Must be between 2 and 25 in length.");
      if (code === "taken") return json({ message: "Vanity URL is taken or invalid", code: 50020 }, 400);
    }
    serverSettings.vanity_url_code = code;
    const { properties } = guild();
    dispatch("GUILD_UPDATE", { ...properties, roles: serverRoles, emojis: guild().emojis });
  } else if (!unlocked) {
    return json({ message: "Missing Access", code: 50001 }, 403);
  }
  return json({ code: serverSettings.vanity_url_code, uses: 0 });
}
