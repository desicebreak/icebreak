// Server Profile's fields beyond the name, icon and description, its games,
// and Engagement's widget, as docs.discord.food has them.
import { boardGames } from "./profile_tabs.ts";
import { GUILD } from "../base/config.ts";
import { json, notFound } from "../base/http.ts";
import { png } from "../base/images.ts";
import { dispatch } from "../gateway/gateway.ts";
import { guildChannels } from "../guild/channel_list.ts";
import { allGames, foundGame, topGames, wireGame } from "../guild/games.ts";
import { guild } from "../guild/guild_wire.ts";
import { serverSettings } from "../guild/guild.ts";
import { aliceMay, serverRoles } from "../guild/permissions.ts";

type Changes = Partial<typeof serverSettings>;
type Refusal = [field: string, code: string, message: string];

/** What PATCH /guilds/{id}/profile's body changes of the banner's colour, the
 *  traits, the games and the visibility, or the field it's refused for. Only
 *  Unicode emoji are taken, no server's own. */
export function profileChanges(body: any): Changes | Refusal {
  const changes: Changes = {};
  if ("brand_color_primary" in body) {
    if (!/^#[0-9a-f]{6}$/i.test(body.brand_color_primary)) return ["brand_color_primary", "STRING_TYPE_REGEX", "Not a color."];
    changes.brand_color_primary = body.brand_color_primary;
  }
  if ("traits" in body) {
    if (!Array.isArray(body.traits) || body.traits.length > 5) return ["traits", "BASE_TYPE_MAX_LENGTH", "Must be 5 or fewer in length."];
    if (body.traits.some((trait: any) => trait.emoji_id)) return ["traits", "INVALID_EMOJI", "Invalid emoji."];
    if (body.traits.some((trait: any) => !trait.label)) return ["traits", "BASE_TYPE_REQUIRED", "This field is required."];
    changes.traits = body.traits.map((trait: any, position: number) => ({
      emoji_id: null, emoji_name: trait.emoji_name ?? null, emoji_animated: false, label: trait.label, position,
    }));
  }
  if ("game_application_ids" in body) {
    const ids = body.game_application_ids;
    if (!Array.isArray(ids) || ids.length > 20) return ["game_application_ids", "BASE_TYPE_MAX_LENGTH", "Must be 20 or fewer in length."];
    changes.game_application_ids = ids;
  }
  if ("visibility" in body) {
    if (![1, 2, 3].includes(body.visibility)) return ["visibility", "BASE_TYPE_CHOICES", "Value must be one of {1, 2, 3}."];
    changes.visibility = body.visibility;
  }
  return changes;
}

// Each style of the widget's image, as the real ones are in proportion: its
// size, and how far its server's own part reaches beside or over Discord's.
const STYLES: Record<string, [width: number, height: number, across: number, down: number]> = {
  shield: [110, 20, 0.66, 1],
  banner1: [320, 76, 1, 0.75],
  banner2: [320, 38, 0.62, 1],
  banner3: [320, 76, 1, 0.5],
  banner4: [320, 170, 1, 0.45],
};

/** GET /api/guilds/{id}/widget.png, which takes no token: an image for each
 *  style, a white square for the icon on dark over Discord's blue, or the
 *  refusal for a widget that's off. */
export function widgetImage(path: string, url: URL): Response | null {
  const m = path.match(/^\/api\/guilds\/(\d+)\/widget\.png$/);
  if (!m) return null;
  if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
  if (!serverSettings.widget_enabled) return json({ message: "Widget Disabled", code: 50004 }, 403);
  const style = STYLES[url.searchParams.get("style") ?? "shield"];
  if (!style) return json({ message: "Invalid Form Body", code: 50035 }, 400);
  const [width, height, across, down] = style;
  const side = Math.floor(height * down * 0.6);
  const edge = Math.floor((height * down - side) / 2);
  const image = png(width, height, (x, y) => {
    if (x >= edge && x < edge + side && y >= edge && y < edge + side) return [255, 255, 255, 255];
    return x < width * across && y < height * down ? [44, 47, 51, 255] : [88, 101, 242, 255];
  });
  return new Response(image, { headers: { "content-type": "image/png" } });
}

export async function serverProfileRoutes(req: Request, path: string, _origin: string, url: URL, method: string): Promise<Response | null> {
  // As Discord's web client asks while a game is typed: lowercase, 100
  // characters at most, in one of its three groups. "stardew" fails, so a
  // search has only Icebreak's own list for it.
  if (method === "GET" && path === "/games/autocomplete") {
    const q = url.searchParams.get("q") ?? "";
    const known = ["showcase", "default", "catalog"].includes(url.searchParams.get("filter_group") ?? "");
    if (!q || q.length > 100 || q !== q.toLowerCase() || !known) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    if (q.startsWith("stardew")) return json({ message: "500: Internal Server Error", code: 0 }, 500);
    return json(allGames.filter((game) => game.name.toLowerCase().includes(q)).map(foundGame));
  }
  if (method === "GET" && path === "/games") {
    const ids = url.searchParams.getAll("game_ids");
    if (ids.length < 1 || ids.length > 25) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    return json([...allGames.filter((game) => ids.includes(game.id)).map(wireGame), ...boardGames(ids)]);
  }
  const m = path.match(/^\/guilds\/(\d+)\/(top-games|widget)$/);
  if (!m) return null;
  if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
  if (!aliceMay(5)) return json({ message: "Missing Permissions", code: 50013 }, 403);
  if (m[2] === "top-games") return method === "GET" ? json({ top_games: topGames }) : null;
  if (method === "PATCH") {
    const body: any = await req.json().catch(() => ({}));
    if (body.channel_id && !guildChannels().some((known: any) => known.id === body.channel_id)) {
      return notFound("Unknown Channel", 10003);
    }
    if ("enabled" in body) serverSettings.widget_enabled = !!body.enabled;
    if ("channel_id" in body) serverSettings.widget_channel_id = body.channel_id;
    const { properties } = guild();
    dispatch("GUILD_UPDATE", { ...properties, roles: serverRoles, emojis: guild().emojis });
  } else if (method !== "GET") {
    return null;
  }
  return json({ enabled: serverSettings.widget_enabled, channel_id: serverSettings.widget_channel_id });
}
