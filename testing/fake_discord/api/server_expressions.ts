// Emoji, stickers, deleting and editing the server.
import { ALICE, GUILD } from "../base/config.ts";
import { users } from "../base/users.ts";
import { snowflake } from "../base/ids.ts";
import { json, notFound } from "../base/http.ts";
import { logAudit, removed } from "../chat/members.ts";
import { keepPicture } from "../chat/profiles.ts";
import { dispatch } from "../gateway/gateway.ts";
import { aliceMay, serverRoles } from "../guild/permissions.ts";
import { messages, nextId } from "../chat/messages.ts";
import { guildChannel, leftServer, madeChannels, setLeftServer } from "../guild/channels.ts";
import {
  emojiSlots,
  expressions,
  STICKER_PACKS,
  stickerSlots,
  topEmojiAsks,
  wireEmoji,
  wireSticker,
  type ServerEmoji,
  type ServerSticker,
} from "../guild/expressions.ts";
import { ACTIVITY_FEED, heldForMfa, MUTABLE_FEATURES, serverSettings } from "../guild/guild.ts";
import { guildChannels } from "../guild/channel_list.ts";
import { guild } from "../guild/guild_wire.ts";

/** Access and Community in PATCH /guilds/{id}: the features a client may
 *  change (Safety Setup's and the Activity Feed's too), the owner's content level, and Community's channels, where "1"
 *  makes #rules, or #moderator-only for the updates. COMMUNITY and DISCOVERABLE take
 *  Administrator, and DISCOVERABLE more than "Server" has. */
function guildFeatures(body: any, changes: Partial<typeof serverSettings>, invalid: (field: string, code: string, message: string) => Response): Response | null {
  for (const field of ["rules_channel_id", "public_updates_channel_id", "safety_alerts_channel_id"] as const) {
    if (!(field in body)) continue;
    let id = body[field];
    if (field !== "safety_alerts_channel_id" && id === "1") {
      id = nextId(Date.now());
      const channel = guildChannel(id, field === "rules_channel_id" ? "rules" : "moderator-only", 0, 0, null);
      messages.set(id, []);
      madeChannels.set(id, channel);
      dispatch("CHANNEL_CREATE", channel);
    }
    if (id !== null && !guildChannels().some((known: any) => known.id === id && known.type === 0)) {
      return invalid(field, "CHANNEL_TYPE_INVALID", "Invalid channel type");
    }
    changes[field] = id;
  }
  if ("preferred_locale" in body) changes.preferred_locale = String(body.preferred_locale);
  if ("description" in body) {
    if (String(body.description ?? "").length > 300) return invalid("description", "BASE_TYPE_MAX_LENGTH", "Must be 300 or fewer in length.");
    changes.description = body.description || null;
  }
  if ("owner_configured_content_level" in body) {
    if (![0, 1, 2, 3].includes(body.owner_configured_content_level)) {
      return invalid("owner_configured_content_level", "BASE_TYPE_CHOICES", "Value must be one of {0, 1, 2, 3}.");
    }
    changes.owner_configured_content_level = body.owner_configured_content_level;
  }
  if ("features" in body) {
    if (!Array.isArray(body.features)) return invalid("features", "BASE_TYPE_BAD_TYPE", "Only lists may be used in an array.");
    const wanted: string[] = body.features.map(String);
    const differs = (feature: string) => wanted.includes(feature) !== serverSettings.features.includes(feature);
    if ((differs("COMMUNITY") || differs("DISCOVERABLE")) && !aliceMay(3)) return json({ message: "Missing Permissions", code: 50013 }, 403);
    if (differs("DISCOVERABLE") && wanted.includes("DISCOVERABLE")) {
      return invalid("features", "GUILD_DISCOVERY_REQUIREMENTS", "This server doesn't meet Server Discovery's requirements.");
    }
    if (differs("PRUNE_REQUIRES_ADMIN") && serverSettings.owner !== ALICE) return json({ message: "Missing Permissions", code: 50013 }, 403);
    if (ACTIVITY_FEED.every((feature) => wanted.includes(feature))) {
      return invalid("features", "GUILD_FEATURES_INVALID", "Only one of these features can be set.");
    }
    // What a client may not turn stays as it is, sent or left out.
    const mutable = (feature: string) => MUTABLE_FEATURES.includes(feature);
    changes.features = [...serverSettings.features.filter((known) => !mutable(known)), ...wanted.filter(mutable)];
  }
  return null;
}

export async function serverExpressionsRoutes(req: Request, path: string, origin: string, url: URL, method: string, login: string | null, where: () => string | undefined): Promise<Response | null> {
  let m: RegExpMatchArray | null;

  // Discord's default sticker packs, which its client offers beside a
  // server's own; the CDN serves their stickers like any other.
  if (method === "GET" && path === "/sticker-packs") return json(STICKER_PACKS);

  // The emoji picker's "Top Emojis": "Server"'s custom emoji, the newest the
  // most used, listed by no particular order but each with its rank.
  if (method === "GET" && (m = path.match(/^\/guilds\/(\d+)\/top-emojis$/))) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    topEmojiAsks.push(m[1]);
    const count = expressions.emojis.length;
    return json({ items: expressions.emojis.map((emoji, at) => ({ emoji_id: emoji.id, emoji_rank: count - at })) });
  }

  // Emoji and Stickers in Server Settings. GET /guilds/{id}/emojis lists
  // "Server"'s emoji with who uploaded each; POST adds one from `{name,
  // image}`, a data URI under 256 KB; PATCH renames one and DELETE removes
  // it, each sending GUILD_EMOJIS_UPDATE. Stickers likewise at
  // /guilds/{id}/stickers, a new one as multipart form data with `name`,
  // `tags`, `description` and `file`, a PNG, APNG or GIF under 512 KB,
  // sending GUILD_STICKERS_UPDATE. Create Expressions, which Alice's Crew
  // has, adds them and changes one's own; Manage Expressions any. Each
  // kind of emoji has 50 slots, more by boost level, as premium_features
  // says; stickers 5, 15, 30 or 60.
  if ((m = path.match(/^\/guilds\/(\d+)\/(emojis|stickers)(?:\/(\d+))?$/))) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    const manage = aliceMay(30);
    const create = manage || aliceMay(43);
    // Listing takes no permission, as any member may list a server's emoji and
    // stickers; adding and changing them do. Who uploaded each comes only to
    // those who may.
    if (!create && method !== "GET") return json({ message: "Missing Permissions", code: 50013 }, 403);
    const emojis = m[2] === "emojis";
    const id = m[3];
    const invalid = (field: string, code: string, message: string) =>
      json({ message: "Invalid Form Body", code: 50035, errors: { [field]: { _errors: [{ code, message }] } } }, 400);
    const known: { id: string; user: string }[] = emojis ? expressions.emojis : expressions.stickers;
    const found = id ? known.find((item) => item.id === id) : undefined;
    if (id && !found) return notFound(emojis ? "Unknown Emoji" : "Unknown Sticker", emojis ? 10014 : 10060);
    if (found && !manage && found.user !== ALICE) return json({ message: "Missing Permissions", code: 50013 }, 403);
    const changed = () => {
      if (emojis) dispatch("GUILD_EMOJIS_UPDATE", { guild_id: GUILD, emojis: expressions.emojis.map((emoji) => wireEmoji(emoji)) });
      else dispatch("GUILD_STICKERS_UPDATE", { guild_id: GUILD, stickers: expressions.stickers.map((sticker) => wireSticker(sticker)) });
    };
    const nameOk = (name: unknown, low: number, high: number) =>
      typeof name === "string" && name.length >= low && name.length <= high;
    if (method === "GET" && !id) {
      return json(emojis
        ? expressions.emojis.map((emoji) => wireEmoji(emoji, create))
        : expressions.stickers.map((sticker) => wireSticker(sticker, create)));
    }
    if (method === "DELETE" && found) {
      if (emojis) expressions.emojis = expressions.emojis.filter((emoji) => emoji.id !== id);
      else expressions.stickers = expressions.stickers.filter((sticker) => sticker.id !== id);
      expressions.pictures.delete(id!);
      logAudit(emojis ? 62 : 92, id!);
      changed();
      return new Response(null, { status: 204 });
    }
    if (method === "PATCH" && found) {
      const body: any = await req.json().catch(() => ({}));
      if (emojis) {
        const emoji = found as ServerEmoji;
        if ("name" in body) {
          if (!nameOk(body.name, 2, 32) || !/^\w+$/.test(body.name)) return invalid("name", "BASE_TYPE_BAD_LENGTH", "Must be between 2 and 32 in length.");
          emoji.name = body.name;
        }
        logAudit(61, emoji.id);
        changed();
        return json(wireEmoji(emoji, true));
      }
      const sticker = found as ServerSticker;
      if ("name" in body) {
        if (!nameOk(body.name, 2, 30)) return invalid("name", "BASE_TYPE_BAD_LENGTH", "Must be between 2 and 30 in length.");
        sticker.name = body.name;
      }
      if ("tags" in body) sticker.tags = String(body.tags);
      if ("description" in body) {
        const description = body.description ?? "";
        if (description !== "" && !nameOk(description, 2, 100)) return invalid("description", "BASE_TYPE_BAD_LENGTH", "Must be between 2 and 100 in length.");
        sticker.description = description;
      }
      logAudit(91, sticker.id);
      changed();
      return json(wireSticker(sticker, true));
    }
    if (method === "POST" && !id && emojis) {
      const body: any = await req.json().catch(() => ({}));
      if (!nameOk(body.name, 2, 32) || !/^\w+$/.test(body.name)) return invalid("name", "BASE_TYPE_BAD_LENGTH", "Must be between 2 and 32 in length.");
      const image = typeof body.image === "string" && body.image.match(/^data:(image\/(?:png|jpeg|gif|webp));base64,(.+)$/);
      if (!image) return invalid("image", "IMAGE_INVALID", "Invalid image data");
      const data = Uint8Array.from(Buffer.from(image[2]!, "base64"));
      if (data.length > 256 * 1024) return json({ message: "File cannot be larger than 256.0 kb.", code: 50045 }, 400);
      const animated = image[1] === "image/gif";
      if (expressions.emojis.filter((emoji) => emoji.animated === animated).length >= emojiSlots()) {
        return animated
          ? json({ message: `Maximum number of animated emojis reached (${emojiSlots()})`, code: 30018 }, 400)
          : json({ message: `Maximum number of emojis reached (${emojiSlots()})`, code: 30008 }, 400);
      }
      const emoji = { id: snowflake(Date.now(), 3000 + (expressions.made++ % 1000)), name: body.name, animated, user: ALICE };
      expressions.emojis.push(emoji);
      expressions.pictures.set(emoji.id, { type: image[1]!, data });
      logAudit(60, emoji.id, { changes: [{ key: "name", new_value: emoji.name }] });
      changed();
      return json(wireEmoji(emoji, true), 201);
    }
    if (method === "POST" && !id) {
      const form = await req.formData().catch(() => null);
      const file = form?.get("file");
      if (!form || !(file instanceof Blob)) return invalid("file", "BASE_TYPE_REQUIRED", "This field is required");
      const field = (key: string) => String(form.get(key) ?? "");
      const name = field("name");
      const description = field("description");
      if (!nameOk(name, 2, 30)) return invalid("name", "BASE_TYPE_BAD_LENGTH", "Must be between 2 and 30 in length.");
      if (description !== "" && !nameOk(description, 2, 100)) return invalid("description", "BASE_TYPE_BAD_LENGTH", "Must be between 2 and 100 in length.");
      if (field("tags") === "") return invalid("tags", "BASE_TYPE_REQUIRED", "This field is required");
      const data = new Uint8Array(await file.arrayBuffer());
      if (data.length > 512 * 1024) return json({ message: "File cannot be larger than 512.0 kb.", code: 50045 }, 400);
      const head = Buffer.from(data.subarray(0, Math.min(data.length, 4096)));
      const png = head.subarray(0, 4).equals(Buffer.from([0x89, 0x50, 0x4e, 0x47]));
      const format = head.toString("ascii", 0, 4) === "GIF8" ? 4 : png ? (head.includes("acTL") ? 2 : 1) : 0;
      if (format === 0) return json({ message: "Invalid Asset", code: 50046 }, 400);
      if (expressions.stickers.length >= stickerSlots()) {
        return json({ message: `Maximum number of stickers reached (${stickerSlots()})`, code: 30039 }, 400);
      }
      const sticker = {
        id: snowflake(Date.now(), 3500 + (expressions.made++ % 500)), name, tags: field("tags"), description,
        format_type: format, user: ALICE,
      };
      expressions.stickers.push(sticker);
      expressions.pictures.set(sticker.id, { type: format === 4 ? "image/gif" : "image/png", data });
      logAudit(90, sticker.id, { changes: [{ key: "name", new_value: name }] });
      changed();
      return json(wireSticker(sticker, true), 201);
    }
    return json({ message: "405: Method Not Allowed", code: 0 }, 405);
  }

  // Delete Server and Transfer Ownership, as only the owner may. POST
  // /guilds/{id}/delete deletes "Server": Alice is out of it, as she is
  // after leaving it, with GUILD_DELETE, until /_control/rejoin. PATCH
  // /guilds/{id} with `owner_id` gives it to a member, with GUILD_UPDATE:
  // with Alice's 2FA on, Discord has her confirm it (60003); off, `code`
  // must be the one PUT /guilds/{id}/pincode emailed, always "424242",
  // else 50035.
  if (method === "POST" && (m = path.match(/^\/guilds\/(\d+)\/delete$/))) {
    if (m[1] !== GUILD || leftServer) return notFound("Unknown Guild", 10004);
    if (serverSettings.owner !== ALICE) return json({ message: "Missing Permissions", code: 50013 }, 403);
    if (serverSettings.alice_mfa) {
      const held = heldForMfa(req);
      if (held) return held;
    }
    setLeftServer(true);
    dispatch("GUILD_DELETE", { id: GUILD });
    return new Response(null, { status: 204 });
  }
  if (method === "PUT" && (m = path.match(/^\/guilds\/(\d+)\/pincode$/))) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (serverSettings.owner !== ALICE) return json({ message: "Missing Permissions", code: 50013 }, 403);
    serverSettings.pincode = "424242";
    return new Response(null, { status: 204 });
  }
  if (method === "PATCH" && (m = path.match(/^\/guilds\/(\d+)$/)) && m[1] === GUILD) {
    const body: any = await req.clone().json().catch(() => ({}));
    if ("owner_id" in body) {
      if (serverSettings.owner !== ALICE) return json({ message: "Missing Permissions", code: 50013 }, 403);
      const owner = String(body.owner_id);
      const member = Object.values(users).find((user) => user.id === owner);
      if (!member || owner === ALICE || removed.has(owner)) return notFound("Unknown Member", 10007);
      if (serverSettings.alice_mfa) {
        const held = heldForMfa(req);
        if (held) return held;
      } else if (body.code === null || body.code === undefined || body.code !== serverSettings.pincode) {
        return json({
          message: "Invalid Form Body", code: 50035,
          errors: { code: { _errors: [{ code: "INVALID_PINCODE", message: "Invalid verification code." }] } },
        }, 400);
      }
      serverSettings.owner = owner;
      serverSettings.pincode = null;
      logAudit(1, GUILD, { changes: [{ key: "owner_id", old_value: ALICE, new_value: owner }] });
      const { properties } = guild();
      dispatch("GUILD_UPDATE", { ...properties, roles: serverRoles, emojis: guild().emojis });
      return json({ ...properties, roles: serverRoles, emojis: guild().emojis });
    }
  }

  // "Server" itself: Engagement and Boost Perks in Server Settings. A
  // banner needs boost level 2 or BANNER, a GIF one level 3 or
  // ANIMATED_BANNER, and an invite background level 1 or INVITE_SPLASH;
  // the refusals' wording is the fake's.
  if ((m = path.match(/^\/guilds\/(\d+)$/)) && (method === "GET" || method === "PATCH")) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (method === "PATCH") {
      if (!aliceMay(5)) return json({ message: "Missing Permissions", code: 50013 }, 403);
      const body: any = await req.json().catch(() => ({}));
      const invalid = (field: string, code: string, message: string) =>
        json({ message: "Invalid Form Body", code: 50035, errors: { [field]: { _errors: [{ code, message }] } } }, 400);
      const tier = serverSettings.premium_tier;
      const has = (feature: string) => serverSettings.features.includes(feature);
      const channel = (id: unknown, type: number) =>
        id === null || guildChannels().some((known: any) => known.id === id && known.type === type);
      const changes: Partial<typeof serverSettings> = {};
      if ("system_channel_id" in body) {
        if (!channel(body.system_channel_id, 0)) return invalid("system_channel_id", "CHANNEL_TYPE_INVALID", "Invalid channel type");
        changes.system_channel_id = body.system_channel_id;
      }
      if ("afk_channel_id" in body) {
        if (!channel(body.afk_channel_id, 2)) return invalid("afk_channel_id", "CHANNEL_TYPE_INVALID", "Invalid channel type");
        changes.afk_channel_id = body.afk_channel_id;
      }
      if ("afk_timeout" in body) {
        if (![60, 300, 900, 1800, 3600].includes(body.afk_timeout)) {
          return invalid("afk_timeout", "BASE_TYPE_CHOICES", "Value must be one of {60, 300, 900, 1800, 3600}.");
        }
        changes.afk_timeout = body.afk_timeout;
      }
      if ("system_channel_flags" in body) changes.system_channel_flags = Number(body.system_channel_flags) || 0;
      if ("default_message_notifications" in body) {
        if (![0, 1].includes(body.default_message_notifications)) {
          return invalid("default_message_notifications", "BASE_TYPE_CHOICES", "Value must be one of {0, 1}.");
        }
        changes.default_message_notifications = body.default_message_notifications;
      }
      if ("premium_progress_bar_enabled" in body) changes.premium_progress_bar_enabled = !!body.premium_progress_bar_enabled;
      const refused = guildFeatures(body, changes, invalid);
      if (refused) return refused;
      // Safety Setup's; a Community server can't go below its lowest.
      const community = (changes.features ?? serverSettings.features).includes("COMMUNITY");
      if ("verification_level" in body) {
        const level = body.verification_level;
        if (![0, 1, 2, 3, 4].includes(level) || (community && level === 0)) {
          return invalid("verification_level", "BASE_TYPE_CHOICES", "Value must be one of {1, 2, 3, 4}.");
        }
        changes.verification_level = level;
      }
      if ("explicit_content_filter" in body) {
        const level = body.explicit_content_filter;
        if (![0, 1, 2].includes(level) || (community && level !== 2)) {
          return invalid("explicit_content_filter", "BASE_TYPE_CHOICES", "Value must be one of {2}.");
        }
        changes.explicit_content_filter = level;
      }
      for (const [field, level, feature] of [["banner", 2, "BANNER"], ["splash", 1, "INVITE_SPLASH"]] as const) {
        if (!(field in body)) continue;
        if (body[field] === null) {
          changes[field] = null;
          continue;
        }
        if (tier < level && !has(feature)) {
          return invalid(field, "GUILD_FEATURE_REQUIRED", `This server needs boost level ${level} for that.`);
        }
        const kept = keepPicture(body[field]);
        if ("error" in kept) return invalid(field, "IMAGE_INVALID", kept.error);
        if (kept.hash.startsWith("a_") && (field === "splash" || (tier < 3 && !has("ANIMATED_BANNER")))) {
          return invalid(field, "GUILD_FEATURE_REQUIRED", "This server needs boost level 3 for that.");
        }
        changes[field] = kept.hash;
      }
      const logged = Object.entries(changes)
        .filter(([key, value]) => (serverSettings as any)[key] !== value)
        .map(([key, value]) => ({
          key: key === "banner" || key === "splash" ? `${key}_hash` : key,
          old_value: (serverSettings as any)[key],
          new_value: value,
        }));
      if (logged.length > 0) logAudit(1, GUILD, { changes: logged });
      Object.assign(serverSettings, changes);
      const { properties } = guild();
      dispatch("GUILD_UPDATE", { ...properties, roles: serverRoles, emojis: guild().emojis });
    }
    const { properties } = guild();
    return json({ ...properties, roles: serverRoles, emojis: guild().emojis, stickers: [] });
  }

  return null;
}
