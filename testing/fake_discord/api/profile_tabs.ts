// What a profile's tabs ask for: what someone did lately, the games on their
// board and their wishlist, and with `--full-profiles` the profiles that have
// them.
import { args } from "../base/config.ts";
import { json, notFound } from "../base/http.ts";
import { iso, snowflake } from "../base/ids.ts";
import { ENDFIELD, identities, widgetConfigs } from "./game_card.ts";
import { users } from "../base/users.ts";

const WISHLIST = "1600000000000000090";
const GAMES = [
  "Factorio", "Celeste", "Hades", "Balatro", "Outer Wilds", "Rocket League",
  "Hollow Knight", "Stardew Valley", "Portal 2", "Tunic", "Rain World", "Noita",
].map((name, n) => ({ id: String(1_600_000_000_000_000_100n + BigInt(n)), name }));

/** Those of the board's games asked for, as `GET /games` gives them. */
export const boardGames = (ids: string[]) =>
  GAMES.filter((game) => ids.includes(game.id)).map((game, n) => ({
    ...game, media: { cover: { type: "hash", value: `c0${n}` }, icon: null },
  }));

/** With `--full-profiles`, what Bob's profile has besides: his two colours, a
 *  board, a public wishlist, connections and more badges. Dave's is private,
 *  which hides his bio, pronouns, badges and connections. */
export function fullProfile(user: string, profile: any): any {
  if (!args["full-profiles"]) return profile;
  if (user === users.dave!.id) {
    return {
      ...profile, private: true, badges: [], connected_accounts: [],
      user: { ...profile.user, bio: "" },
      user_profile: { ...profile.user_profile, bio: "", pronouns: "" },
    };
  }
  if (user !== users.bob!.id) return profile;
  const bio = [
    "Plays bass in a **ska** band.", "", "Ask me about:", "- https://example.com/gigs", "- trains", "- soldering",
    "", "Usually up late. If it's urgent, call; I won't see a message till noon.",
  ].join("\n");
  const list = (type: string, games: typeof GAMES) => ({
    id: type, data: { type, games: games.map((game) => ({ game_id: game.id, comment: null, tags: [] })) },
  });
  return {
    ...profile,
    user: { ...profile.user, bio },
    user_profile: { ...profile.user_profile, bio, theme_colors: [0x00ffff, 0xff6600] },
    badges: [
      ...profile.badges,
      ...Array.from({ length: 9 }, (_, n) => ({ id: `badge_${n}`, description: `Badge ${n + 1}`, icon: `bade${n}` })),
    ],
    widgets: [
      { id: "card", data: { type: "application", application_id: ENDFIELD } },
      list("favorite_games", GAMES.slice(0, 1)), list("played_games", GAMES.slice(1)),
    ],
    wishlist_settings: { [WISHLIST]: { updated_at: iso(Date.now()), visibility: 1 } },
    connected_accounts: [
      { type: "steam", id: "76561190000000000", name: "bassbob", verified: true, metadata: { created_at: "2014-03-02T00:00:00" } },
      { type: "github", id: "1", name: "bob-codes", verified: true },
      { type: "spotify", id: "bob", name: "Bob", verified: true },
    ],
  };
}

export async function profileTabsRoutes(_req: Request, path: string, _origin: string, url: URL, method: string): Promise<Response | null> {
  if (method !== "GET") return null;
  const outbox = path.match(/^\/content-inventory\/users\/(\d+)\/outbox$/);
  if (outbox) {
    const hour = 3_600_000;
    const entry = (n: number, type: number, extra: object) => ({
      id: snowflake(Date.now() - n * hour, n), author_id: outbox[1], content_type: type,
      ended_at: iso(Date.now() - n * hour), extra,
    });
    const full = args["full-profiles"] && outbox[1] === users.bob!.id;
    return json({
      entries: full
        ? [
            entry(2, 1, { game_name: "Hades", application_id: GAMES[2]!.id }),
            entry(5, 5, { entries: [{ media: { title: "A Message to You Rudy", artists: [{ name: "The Specials" }] } }] }),
            entry(28, 1, { game_name: "Rocket League", application_id: GAMES[5]!.id }),
          ]
        : [],
    });
  }
  const linked = path.match(/^\/users\/(\d+)\/application-identities$/);
  if (linked) return json({ identities: linked[1] === users.bob!.id ? identities : [] });
  if (path === `/applications/${ENDFIELD}/widget-configs`) return json(widgetConfigs);
  if (path === `/wishlists/${WISHLIST}` && args["full-profiles"]) {
    const item = (n: number, name: string, asset: object) => ({
      sku_id: String(1_500_000_000_000_000_000n + BigInt(n)), sku_name: name, sku_product_line: 7,
      collectibles_item: asset,
    });
    return json({
      id: WISHLIST, user_id: users.bob!.id,
      wishlist_items: [
        item(2, "Nebula nameplate", { type: 2, sku_id: "1500000000000000002" }),
        item(4, "Petal nameplate", { type: 2, sku_id: "1500000000000000004" }),
      ],
    });
  }
  return /^\/wishlists\/\d+$/.test(path) ? notFound("Unknown Wishlist") : null;
}
