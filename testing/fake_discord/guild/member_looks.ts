// How the people of `--members` look and what they play.
import { args, GUILD, nameplateSkus } from "../base/config.ts";
import type { User } from "../base/users.ts";
import { nameStyleSample } from "../chat/history_inputs.ts";

/** With `--member-looks`, what the nth person of `--members` or the crowd
 *  wears: every second a name style, every third a decoration, every fourth
 *  a nameplate, every fifth a server tag. */
export function memberLook(n: number): Pick<User, "style" | "decoration" | "nameplate"> & { clan?: unknown } {
  if (!args["member-looks"]) return {};
  const palettes = ["bubble_gum", "sky", "violet", "teal", "forest", "sunset"];
  const decorations = ["1500000000000000001", "1500000000000000003", "1500000000000000005"];
  const nameplate = n % 4 === 1 ? { sku: String(1_500_000_000_000_000_100n + BigInt(n % 6)), palette: palettes[n % 6]! } : undefined;
  if (nameplate) nameplateSkus.add(nameplate.sku);
  return {
    ...(n % 2 === 0 ? { style: nameStyleSample(n / 2).style } : {}),
    ...(n % 3 === 0 ? { decoration: decorations[(n / 3) % 3] } : {}),
    ...(nameplate ? { nameplate } : {}),
    ...(n % 5 === 2
      ? { clan: { identity_guild_id: GUILD, identity_enabled: true, tag: ["GG", "ZAP", "MOON", "404"][n % 4], badge: "bobtag" } }
      : {}),
  };
}

/** With `--member-looks`, the nth listed person's presence: online, idle,
 *  do not disturb or on a phone in turn, with a custom status or a game. */
export function lookPresence(n: number): any {
  if (!args["member-looks"]) return { status: "online", activities: [] };
  const status = ["online", "idle", "dnd", "online"][n % 4]!;
  const activities =
    n % 3 === 1
      ? [{ type: 4, name: "Custom Status", state: `status line ${n}`, emoji: { name: "🌙", id: null } }]
      : n % 3 === 2
        ? [{ type: 0, name: ["Factorio", "Celeste", "Hades", "Balatro"][n % 4] }]
        : [];
  return { status, activities, ...(n % 4 === 3 ? { client_status: { mobile: status } } : {}) };
}

/** With `--member-looks`, the listed people's profiles: every tenth a moving
 *  banner, the other even ones a banner picture, the odd ones a colour. */
export const lookProfiles = new Map<string, { bio: string; pronouns: string; banner: string | null; accent_color: number | null }>();
