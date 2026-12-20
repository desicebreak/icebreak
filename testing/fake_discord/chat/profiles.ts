// User profiles, badges and the checks on what a profile may hold.
import { ALICE, GUILD, PROFILE_FRAME, world } from "../base/config.ts";
import { users, type User } from "../base/users.ts";
import { wireUser } from "../base/looks.ts";
import { crc32 } from "../base/images.ts";
import { json } from "../base/http.ts";
import { aliceProfile, member, serverProfile, uploadedPictures } from "./members.ts";
import { lookProfiles } from "../guild/member_looks.ts";
import { statusBot } from "../app/external.ts";
import { envProfile } from "../app/env.ts";

export const IRONCLAD_ICON = "/assets/content/d705628490898f2cc22d669cf8b415bc03fed1ddaf98a2a8cbd97442a509293c.svg";

export let badgeReads = 0;
export function setBadgeReads<T extends typeof badgeReads>(value: T): T {
  badgeReads = value;
  return value;
}

// A person's profile as GET /users/{id}/profile gives it, with the server's
// side when asked for with guild_id.
export function wireProfile(user: User, guild: string | null, origin: string) {
  if (world) return envProfile(world, user, guild);
  const bob = user.id === users.bob.id;
  const carol = user.id === users.carol.id;
  // Status Bot posts in the server, so Discord lists it as shared.
  const inServer = (Object.values(users).includes(user) && user.id !== ALICE) || user.id === statusBot.id;
  const isMember = Object.values(users).includes(user);
  const dave = user.id === users.dave.id;
  const profile = user.id === ALICE ? aliceProfile : lookProfiles.get(user.id) ?? {
    bio: bob ? "Plays bass in a **ska** band. Ask me about https://example.com/gigs" : "",
    pronouns: bob ? "he/him" : "",
    banner: bob ? "bob-banner" : dave ? "a_davebanner" : null,
    accent_color: carol ? 0x5865f2 : null,
  };
  return {
    user: { ...wireUser(user), banner: profile.banner, accent_color: profile.accent_color, bio: profile.bio },
    user_profile: {
      ...profile, profile_effect: user.effect ? { id: user.effect, expires_at: null } : null,
      collectibles: dave ? [{ type: 3, sku_id: PROFILE_FRAME }] : [],
    },
    ...(guild === GUILD && isMember
      ? {
          guild_member_profile: guildMemberProfile(user.id),
          guild_member: { ...member(user), bio: serverProfile(user.id).bio },
        }
      : {}),
    mutual_guilds: inServer ? [{ id: GUILD, nick: null }] : [],
    mutual_friends: bob ? [wireUser(users.carol)] : [],
    badges: bob
      ? [
          {
            id: "hypesquad_house_1",
            description: "HypeSquad Bravery",
            icon: "8a88d63823d8a71cd5e390baa45efa02",
            link: "https://support.discord.com/hc/en-us/articles/360035962891",
          },
          { id: "active_developer", description: "Active Developer", icon: "6bdc42827a38498929a4920da12695d9" },
          // A badge that levels up carries only its label and the picture
          // of its level here; GET /users/{id}/badges has the rest.
          { id: "game_time", description: "Spielzeit", icon: "208e1bb66e311286cae364bc6f19277a", simple_icon_url: origin + IRONCLAD_ICON },
        ]
      : [],
    premium_type: null,
  };
}

/** A server profile as GET /users/{id}/profile and PATCH
 *  /guilds/{id}/profile/@me give it. */
export function guildMemberProfile(id: string, guild = GUILD) {
  const profile = serverProfile(id);
  return {
    guild_id: guild,
    pronouns: profile.pronouns,
    bio: profile.bio,
    banner: profile.banner,
    accent_color: null,
    theme_colors: null,
    popout_animation_particle_type: null,
    emoji: null,
    profile_effect: null,
  };
}

/** A picture sent as a data URI, kept for the CDN; its hash, or an error. */
export function keepPicture(uri: unknown): { hash: string } | { error: string } {
  const found = typeof uri === "string" && uri.match(/^data:(image\/(?:png|jpeg|gif|webp));base64,(.+)$/);
  if (!found) return { error: "Invalid image data" };
  const data = Uint8Array.from(Buffer.from(found[2]!, "base64"));
  if (data.length > 10 * 1024 * 1024) return { error: "File cannot be larger than 10240.0 kb." };
  const hash = (found[1] === "image/gif" ? "a_" : "") + crc32(data).toString(16).padStart(8, "0") + data.length.toString(16);
  uploadedPictures.set(hash, { type: found[1]!, data });
  return { hash };
}

/** Discord's answer to a field only Nitro may set. */
export function premiumRequired(field: string) {
  return json(
    {
      message: "Invalid Form Body",
      code: 50035,
      errors: { [field]: { _errors: [{ code: "PREMIUM_REQUIRED", message: "You must be a Nitro subscriber to do that." }] } },
    },
    400,
  );
}

/** Discord's answer to a text longer than it takes. */
export function tooLong(field: string, limit: number) {
  return json(
    {
      message: "Invalid Form Body",
      code: 50035,
      errors: { [field]: { _errors: [{ code: "BASE_TYPE_MAX_LENGTH", message: `Must be ${limit} or fewer in length.` }] } },
    },
    400,
  );
}
