// How a user is put on the wire, with name styles, decorations, nameplates and effects.
import { GUILD, nameplateSkus, PROFILE_EFFECT } from "./config.ts";
import { users, type User } from "./users.ts";
import { apng, crc32, png } from "./images.ts";

// What a person equips from the collectibles shop, as user objects carry it:
// `avatar_decoration_data`, and `collectibles.nameplate`. Their pictures are
// served under /media/v1/collectibles-shop/{sku}/static.
export const COLLECTIBLES_PATH = /^\/media\/v1\/collectibles-shop\/(\d+)\/(static|animated|video)$/;

export function wireUser(user: User) {
  const { decoration, nameplate, style, effect: _effect, ...rest } = user;
  return {
    ...rest,
    discriminator: "0",
    public_flags: 0,
    // Bob wears the server's tag, as Discord sends the server a user
    // chose to represent them, and Alice the one she chose with PUT
    // /users/@me/clan; everyone else has none.
    primary_guild:
      user.id === users.bob.id
        ? { identity_guild_id: GUILD, identity_enabled: true, tag: "BOB", badge: "bobtag" }
        : (user as any).clan ?? null,
    avatar_decoration_data: decoration
      ? { asset: `a_${decoration}`, sku_id: decoration, expires_at: null }
      : null,
    collectibles: nameplate
      ? {
          nameplate: {
            sku_id: nameplate.sku, asset: `nameplates/${nameplate.palette}/`,
            label: `A ${nameplate.palette} nameplate`, palette: nameplate.palette, expires_at: null,
          },
        }
      : null,
    display_name_styles: style ? wireStyle(style) : null,
  };
}

export function wireStyle(style: NonNullable<User["style"]>) {
  return { font_id: style.font, effect_id: style.effect, colors: style.colors };
}

/** What a member equips for "Server" alone, which member objects carry as
 *  `avatar_decoration_data`, `collectibles` and `display_name_styles`:
 *  Dave wears a decoration and a teal nameplate there, and Bob a green neon
 *  Mainframe name. */
export const serverLooks: Record<string, Pick<User, "decoration" | "nameplate" | "style">> = {
  "1400000000000000004": { decoration: "1500000000000000005", nameplate: { sku: "1500000000000000007", palette: "teal" } },
  "1400000000000000002": { style: { font: 14, effect: 3, colors: [0x00ff99] } },
};

for (const look of Object.values(serverLooks)) if (look.nameplate) nameplateSkus.add(look.nameplate.sku);

export const profileEffects = new Set<string>([PROFILE_EFFECT]);

/** A profile effect's picture, 450 by 880 and clear but for a few petals, which
 *  differ by name. The intro and the loop are animated, the others still. */
const effectPictures = new Map<string, Uint8Array>();

export function effectPicture(name: string): Uint8Array {
  const made = effectPictures.get(name);
  if (made) return made;
  const shade = crc32(new TextEncoder().encode(name));
  const petals = (fall: number) => (x: number, y: number) => {
    const petal = (x * 7 + (y - fall) * 13 + (shade & 255)) % 97 < 2 && (x + y) % 5 < 3;
    return petal ? [255, 150 + (shade & 63), 190, 220] : [0, 0, 0, 0];
  };
  const animated = name === "intro" || name === "loop";
  const picture = animated
    ? apng(450, 880, Array.from({ length: 25 }, (_, frame) => petals(frame * 4)), 25)
    : png(450, 880, petals(0));
  effectPictures.set(name, picture);
  return picture;
}

/** A decoration is a ring around a transparent middle, a nameplate a strip
 *  that fades in from its left. */
export function collectiblesOf(spec: Pick<User, "decoration" | "nameplate" | "style" | "effect">) {
  if (spec.nameplate) nameplateSkus.add(spec.nameplate.sku);
  return {
    ...(spec.decoration ? { decoration: spec.decoration } : {}),
    ...(spec.nameplate ? { nameplate: spec.nameplate } : {}),
    ...(spec.style ? { style: spec.style } : {}),
    ...(spec.effect ? { effect: spec.effect } : {}),
  };
}

export function collectiblePicture(sku: string, animated: boolean): Uint8Array {
  if (nameplateSkus.has(sku)) {
    const [width, height] = [448, 84];
    const strip = (shade: number) => (x: number) => [255, shade, 255, Math.round((255 * x) / width)];
    return animated
      ? apng(width, height, [strip(255), strip(120)])
      : png(width, height, strip(255));
  }
  const size = 288;
  const ring = (red: number) => (x: number, y: number) => {
    const radius = Math.hypot(x - size / 2, y - size / 2) / (size / 2);
    return radius > 0.83 && radius < 1 ? [red, 120, 180, 255] : [0, 0, 0, 0];
  };
  return animated
    ? apng(size, size, [ring(255), ring(90), ring(255), ring(90)])
    : png(size, size, ring(255));
}
