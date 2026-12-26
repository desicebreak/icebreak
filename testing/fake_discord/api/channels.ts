// Channels, leaving servers, and Alice's own settings and profile.
import { ALICE, FORUM, GUILD, nitro, world } from "../base/config.ts";
import { users } from "../base/users.ts";
import { settingsOf, wireGuildSettings } from "../base/settings.ts";
import { wireUser } from "../base/looks.ts";
import { empty, json, notFound } from "../base/http.ts";
import { aliceProfile, serverProfile } from "../chat/members.ts";
import { guildMemberProfile, keepPicture, premiumRequired, tooLong } from "../chat/profiles.ts";
import { messages, nextId, post, privates, wirePrivate } from "../chat/messages.ts";
import { threads, visibleThread, wireThread } from "../chat/threads.ts";
import { FORUM_TAGS, forumRequiresTag } from "../chat/forum.ts";
import { dispatch } from "../gateway/gateway.ts";
import {
  alicePermissionsIn,
  mayOverwrite,
  overwriteOf,
  serverPermissions,
  type Overwrite,
} from "../guild/permissions.ts";
import {
  channelEdits,
  channelMoves,
  deletedChannels,
  groupLeaves,
  guildChannel,
  leftServer,
  madeChannels,
  setLeftServer,
  voiceRegions,
  type GuildChannel,
} from "../guild/channels.ts";
import { envGuild } from "../app/env.ts";
import { dispatched } from "../chat/wire_message.ts";
import { guildChannels } from "../guild/channel_list.ts";
import { fillers } from "../seed/fillers.ts";

export async function channelRoutes(req: Request, path: string, origin: string, url: URL, method: string, login: string | null, where: () => string | undefined): Promise<Response | null> {
  let m: RegExpMatchArray | null;

  // "Server"'s channels and categories, which Crew, and so Alice, may
  // manage: making one, reading, changing and deleting it, as Discord does.
  if (method === "POST" && path === `/guilds/${GUILD}/channels`) {
    const body: any = await req.json().catch(() => ({}));
    const type = body.type ?? 0;
    const known = guildChannels();
    const parent = body.parent_id ?? null;
    const invalid =
      typeof body.name !== "string" || body.name.length < 1 || body.name.length > 100 || ![0, 2, 4, 5, 13, 15].includes(type) ||
      (parent !== null && (type === 4 || !known.some((channel) => channel.id === parent && channel.type === 4))) ||
      (body.topic != null && String(body.topic).length > 4096) ||
      (body.rate_limit_per_user != null && !(body.rate_limit_per_user >= 0 && body.rate_limit_per_user <= 21600));
    if (invalid) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    const id = nextId(Date.now());
    // Discord makes text channel names lower case, with dashes for spaces.
    const reads = [0, 5, 15].includes(type);
    const name = reads ? body.name.trim().toLowerCase().replace(/\s+/g, "-") : body.name.trim();
    const siblings = known.filter((channel) => channel.parent_id === parent && (channel.type === 4) === (type === 4));
    const channel = guildChannel(id, name, type, body.position ?? siblings.length, parent);
    channel.permission_overwrites = body.permission_overwrites ?? [];
    if (reads) {
      messages.set(id, []);
      Object.assign(channel, { topic: body.topic ?? null, nsfw: body.nsfw === true, rate_limit_per_user: body.rate_limit_per_user ?? 0 });
    }
    madeChannels.set(id, channel);
    dispatch("CHANNEL_CREATE", channel);
    return json(channel, 201);
  }
  // Dragging channels and categories in the channel list moves them, each
  // `{id, position, parent_id?, lock_permissions?}`, with CHANNEL_UPDATE
  // for each one that changed. Locking a channel's permissions gives it
  // its new category's overwrites.
  if (method === "PATCH" && path === `/guilds/${GUILD}/channels`) {
    const body: any = await req.json().catch(() => null);
    const known = guildChannels();
    const valid = Array.isArray(body) && body.every((entry: any) => {
      const channel = known.find((channel) => channel.id === entry?.id);
      const parent = entry?.parent_id;
      return channel !== undefined && (entry.position === undefined || Number.isInteger(entry.position)) &&
        (parent === undefined || parent === null ||
          (channel.type !== 4 && known.some((other) => other.id === parent && other.type === 4)));
    });
    if (!valid) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    const manageChannels = 1n << 4n;
    if ((serverPermissions(ALICE) & manageChannels) === 0n) return json({ message: "Missing Permissions", code: 50013 }, 403);
    channelMoves.push(body);
    for (const entry of body) {
      const before = known.find((channel) => channel.id === entry.id)!;
      const edit: Partial<GuildChannel> = { ...channelEdits.get(entry.id) };
      if (entry.position !== undefined) edit.position = entry.position;
      if (entry.parent_id !== undefined) edit.parent_id = entry.parent_id;
      const parent = known.find((channel) => channel.id === (edit.parent_id ?? before.parent_id));
      if (entry.lock_permissions === true && parent) edit.permission_overwrites = parent.permission_overwrites;
      channelEdits.set(entry.id, edit);
      const after = guildChannels().find((channel) => channel.id === entry.id)!;
      if (JSON.stringify(after) !== JSON.stringify(before)) dispatch("CHANNEL_UPDATE", after);
    }
    return empty();
  }
  if (method === "GET" && (m = path.match(/^\/channels\/(\d+)$/)) && threads.has(m[1]!)) {
    return json(wireThread(threads.get(m[1]!)!));
  }
  const envServer = (m = path.match(/^\/channels\/(\d+)$/)) ? world?.channelGuild.get(m[1]!) : undefined;
  if (method === "GET" && envServer) return json(envGuild(envServer).channels.find((channel) => channel.id === m![1]));
  if (method === "GET" && (path === "/voice/regions" || /^\/guilds\/\d+\/regions$/.test(path))) {
    return json(voiceRegions);
  }
  // A channel's overwrites, one at a time, as Channel Permissions saves them.
  if ((m = path.match(/^\/channels\/(\d+)\/permissions\/(\d+)$/)) && guildChannels().some((channel) => channel.id === m![1])) {
    const [id, target] = [m[1]!, m[2]!];
    const refused = () => json({ message: "Missing Permissions", code: 50013 }, 403);
    const channel = () => guildChannels().find((known) => known.id === id)!;
    const others = (channel().permission_overwrites as Overwrite[]).filter((known) => known.id !== target);
    let overwrites: Overwrite[];
    if (method === "PUT") {
      const overwrite = overwriteOf(await req.json().catch(() => ({})), target);
      if (!mayOverwrite(channel(), [overwrite])) return refused();
      overwrites = [...others, overwrite];
    } else if (method === "DELETE") {
      if (!mayOverwrite(channel(), [])) return refused();
      overwrites = others;
    } else {
      return notFound("404: Not Found", 0);
    }
    channelEdits.set(id, { ...channelEdits.get(id), permission_overwrites: overwrites });
    dispatch("CHANNEL_UPDATE", channel());
    return empty();
  }
  // Renaming a group DM, changing/removing its icon, or transferring ownership.
  if (method === "PATCH" && (m = path.match(/^\/channels\/(\d+)$/)) && privates.get(m[1]!)?.type === 3) {
    const id = m[1]!;
    const channel = privates.get(id)!;
    const body: any = await req.json().catch(() => ({}));
    if ("name" in body && body.name !== null && (typeof body.name !== "string" || body.name.length > 100)) {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    let nameChanged: string | undefined;
    if ("name" in body) {
      const next = body.name ? String(body.name).trim() : "";
      const prev = channel.name ?? "";
      if (next !== prev) {
        channel.name = next || undefined;
        nameChanged = next;
      }
    }
    let iconChanged = false;
    if ("icon" in body) {
      const kept = body.icon === null ? { hash: null } : keepPicture(body.icon);
      if ("error" in kept) return json({ message: kept.error, code: 50035 }, 400);
      if ((channel.icon ?? null) !== kept.hash) {
        channel.icon = kept.hash;
        iconChanged = true;
      }
    }
    if ("owner" in body) {
      if ((channel.owner ?? channel.recipients[0]?.id) !== ALICE) {
        return json({ message: "Missing Permissions", code: 50013 }, 403);
      }
      const next = String(body.owner);
      if (!channel.recipients.some((user) => user.id === next)) {
        return json({ message: "Invalid Form Body", code: 50035 }, 400);
      }
      channel.owner = next;
    }
    const wire = wirePrivate(id, channel, "objects");
    dispatch("CHANNEL_UPDATE", wire);
    if (nameChanged !== undefined) {
      dispatch("MESSAGE_CREATE", dispatched(post(id, users.alice, nameChanged, Date.now(), { type: 4 }), origin));
    }
    if (iconChanged) {
      dispatch("MESSAGE_CREATE", dispatched(post(id, users.alice, "", Date.now(), { type: 5 }), origin));
    }
    return json(wire);
  }
  if ((m = path.match(/^\/channels\/(\d+)$/)) && threads.has(m[1]!)) {
    const thread = threads.get(m[1]!)!;
    const parent = guildChannels().find((channel) => channel.id === thread.parent);
    if (!parent) return notFound("Unknown Channel", 10003);
    const held = alicePermissionsIn(parent);
    const manages = (held & (1n << 34n)) !== 0n;
    if (!manages && !visibleThread(thread)) return notFound("Unknown Channel", 10003);
    if (method === "DELETE") {
      if (!manages) return json({ message: "Missing Permissions", code: 50013 }, 403);
      const wire = wireThread(thread);
      threads.delete(thread.id);
      messages.delete(thread.id);
      dispatch("THREAD_DELETE", { id: thread.id, guild_id: GUILD, parent_id: thread.parent, type: thread.type });
      return json(wire);
    }
    if (method === "PATCH") {
      const body = await req.json().catch(() => ({})) as Record<string, unknown>;
      const { name, applied_tags: tags, archived } = body;
      if (("name" in body && (typeof name !== "string" || !name.trim() || [...name.trim()].length > 100)) ||
        ("archived" in body && typeof archived !== "boolean") ||
        ("applied_tags" in body && (thread.parent !== FORUM || !Array.isArray(tags) ||
          (forumRequiresTag && tags.length === 0) || tags.length > 5 || new Set(tags).size !== tags.length ||
          tags.some((id) => !FORUM_TAGS.some((tag) => tag.id === id))))) {
        return json({ message: "Invalid Form Body", code: 50035 }, 400);
      }
      if (thread.archived && archived !== false) {
        return json({ message: "Thread is archived", code: 50083 }, 400);
      }
      const send = (1n << 11n) | (1n << 38n);
      const reopens = archived === false && !thread.locked && (held & send) === send &&
        name === undefined && tags === undefined;
      const edits = !thread.locked && thread.owner.id === ALICE && archived !== false;
      if (!manages && !edits && !reopens) {
        return json({ message: "Missing Permissions", code: 50013 }, 403);
      }
      if (Array.isArray(tags)) {
        if (!manages && FORUM_TAGS.some((tag) => tag.moderated && tags.includes(tag.id) !== !!thread.tags?.includes(tag.id))) {
          return json({ message: "Missing Permissions", code: 50013 }, 403);
        }
        thread.tags = tags;
      }
      if (typeof name === "string") thread.name = name.trim();
      if (typeof archived === "boolean" && archived !== thread.archived) {
        thread.archived = archived;
        thread.archiveChanged = Date.now();
      }
      const wire = wireThread(thread);
      dispatch("THREAD_UPDATE", wire);
      return json(wire);
    }
  }
  if ((m = path.match(/^\/channels\/(\d+)$/)) && guildChannels().some((channel) => channel.id === m![1])) {
    const id = m[1]!;
    const channel = () => guildChannels().find((known) => known.id === id)!;
    if (method === "GET") return json(channel());
    if (method === "PATCH") {
      const body: any = await req.json().catch(() => ({}));
      const before = channel();
      if (("name" in body && (typeof body.name !== "string" || body.name.length < 1 || body.name.length > 100)) ||
        (body.topic != null && String(body.topic).length > 4096) ||
        (body.rate_limit_per_user != null && !(body.rate_limit_per_user >= 0 && body.rate_limit_per_user <= 21600))) {
        return json({ message: "Invalid Form Body", code: 50035 }, 400);
      }
      const edit: Partial<GuildChannel> = { ...channelEdits.get(id) };
      // Sync Now sends the category's overwrites whole.
      if (Array.isArray(body.permission_overwrites)) {
        const overwrites = body.permission_overwrites.map((overwrite: any) => overwriteOf(overwrite));
        if (!mayOverwrite(before, overwrites)) return json({ message: "Missing Permissions", code: 50013 }, 403);
        edit.permission_overwrites = overwrites;
      }
      if ("name" in body) edit.name = before.type === 0 ? body.name.trim().toLowerCase().replace(/\s+/g, "-") : body.name.trim();
      for (const key of ["position", "parent_id"] as const) if (key in body) (edit as any)[key] = body[key];
      if ("rtc_region" in body) {
        if (before.type !== 2 || (body.rtc_region !== null && !voiceRegions.some((region) => region.id === body.rtc_region))) {
          return json({ message: "Invalid Form Body", code: 50035 }, 400);
        }
        edit.rtc_region = body.rtc_region;
      }
      if (before.type === 0) {
        for (const key of ["topic", "nsfw", "rate_limit_per_user"] as const) if (key in body) (edit as any)[key] = body[key];
      }
      channelEdits.set(id, edit);
      dispatch("CHANNEL_UPDATE", channel());
      return json(channel());
    }
    if (method === "DELETE") {
      const gone = channel();
      deletedChannels.add(id);
      // A category's channels stay, outside any category.
      if (gone.type === 4) {
        for (const child of guildChannels().filter((known) => known.parent_id === id)) {
          channelEdits.set(child.id, { ...channelEdits.get(child.id), parent_id: null });
          dispatch("CHANNEL_UPDATE", { ...child, parent_id: null });
        }
      }
      dispatch("CHANNEL_DELETE", gone);
      return json(gone);
    }
  }

  // Leaving "Server", which Bob owns, as a member rather than lurking.
  if (method === "DELETE" && path === `/users/@me/guilds/${GUILD}`) {
    if (leftServer) return json({ message: "Unknown Guild", code: 10004 }, 404);
    setLeftServer(true);
    dispatch("GUILD_DELETE", { id: GUILD });
    dispatch("GUILD_MEMBER_REMOVE", { guild_id: GUILD, user: wireUser(users.alice) });
    return new Response(null, { status: 204 });
  }

  // Closing a DM takes it out of her list until either of them writes;
  // leaving a group takes her out of it.
  if (method === "DELETE" && (m = path.match(/^\/channels\/(\d+)$/))) {
    const dm = privates.get(m[1]!);
    if (!dm) return notFound("Unknown Channel", 10003);
    if (dm.type === 3) groupLeaves.push({ channel: m[1]!, silent: url.searchParams.get("silent") });
    privates.delete(m[1]!);
    const wire = wirePrivate(m[1]!, dm, "objects");
    dispatch("CHANNEL_DELETE", wire);
    return json(wire);
  }

  // Alice's notification settings for a server or her DMs: what the body
  // gives changes, and the rest stays. Channels' overrides come by id.
  const knownGuild = (guild: string) => guild === GUILD || fillers.some((filler) => filler.id === guild) || !!world?.byId.has(guild);
  const changeGuildSettings = (guild: string, body: any) => {
    const settings = settingsOf(guild);
    for (const key of ["muted", "message_notifications", "suppress_everyone", "suppress_roles", "hide_muted_channels", "flags"] as const) {
      if (key in body) (settings as any)[key] = body[key];
    }
    if ("mute_config" in body) settings.mute_config = body.mute_config;
    if (!settings.muted) settings.mute_config = null;
    for (const [channel, change] of Object.entries<any>(body.channel_overrides ?? {})) {
      const override = settings.overrides.get(channel) ?? { muted: false, mute_config: null, message_notifications: 3, collapsed: false, flags: 0 };
      for (const key of ["muted", "mute_config", "message_notifications", "collapsed", "flags"] as const) {
        if (key in change) (override as any)[key] = change[key];
      }
      if (!override.muted) override.mute_config = null;
      settings.overrides.set(channel, override);
    }
    const wire = wireGuildSettings(guild);
    dispatch("USER_GUILD_SETTINGS_UPDATE", wire);
    return wire;
  };
  if (method === "PATCH" && (m = path.match(/^\/users\/@me\/guilds\/(\d+|@me)\/settings$/))) {
    const guild = m[1]!;
    if (guild !== "@me" && !knownGuild(guild)) return notFound("Unknown Guild", 10004);
    const body: any = await req.json().catch(() => ({}));
    return json(changeGuildSettings(guild, body));
  }
  // Several servers' at once, never her DMs': a list of each one's
  // settings, and an update for each.
  if (method === "PATCH" && path === "/users/@me/guilds/settings") {
    const body: any = await req.json().catch(() => ({}));
    const guilds = Object.entries<any>(body.guilds ?? {});
    if (guilds.length === 0 || guilds.some(([guild]) => !knownGuild(guild))) {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    return json(guilds.map(([guild, change]) => changeGuildSettings(guild, change)));
  }

  // Alice's main profile: her display name and avatar, then her bio,
  // pronouns, banner and banner colour; see "Server members" above.
  if (method === "PATCH" && path === "/users/@me") {
    const body: any = await req.json().catch(() => ({}));
    const alice: any = users.alice;
    // A new username takes her password, and Discord refuses the whole
    // request, changing nothing, when either is wrong.
    if ("username" in body) {
      const next = String(body.username ?? "");
      const password = String(body.password ?? "");
      if (!password || password === "wrong") {
        return json({ message: "Invalid Form Body", code: 50035, errors: { password: { _errors: [{ code: "INVALID_PASSWORD", message: "Password does not match." }] } } }, 400);
      }
      if (next.length < 2 || next.length > 32 || !/^[a-z0-9_.]+$/.test(next) || next.includes("..")) {
        return json({ message: "Invalid Form Body", code: 50035, errors: { username: { _errors: [{ code: "USERNAME_INVALID", message: "Username is invalid." }] } } }, 400);
      }
      if (next === "taken" || Object.values(users).some((u) => u.id !== ALICE && u.username === next)) {
        return json({ message: "Invalid Form Body", code: 50035, errors: { username: { _errors: [{ code: "USERNAME_ALREADY_TAKEN", message: "Username is unavailable." }] } } }, 400);
      }
    }
    if (typeof body.global_name === "string" && body.global_name.length > 32) return tooLong("global_name", 32);
    if ("avatar" in body && body.avatar !== null) {
      if (String(body.avatar).startsWith("data:image/gif") && !nitro) return premiumRequired("avatar");
      const kept = keepPicture(body.avatar);
      if ("error" in kept) return json({ message: "Invalid Form Body", code: 50035, errors: { avatar: { _errors: [{ code: "IMAGE_INVALID", message: kept.error }] } } }, 400);
      alice.avatar = kept.hash;
    } else if ("avatar" in body) {
      alice.avatar = null;
    }
    if ("global_name" in body) alice.global_name = body.global_name || null;
    if ("username" in body) alice.username = String(body.username);
    const wire = { ...wireUser(users.alice), premium_type: nitro ? 2 : 0 };
    dispatch("USER_UPDATE", wire);
    return json(wire);
  }
  if (method === "PUT" && path === "/users/@me/clan") {
    const body: any = await req.json().catch(() => ({}));
    const alice: any = users.alice;
    const guild = body.identity_guild_id;
    if (guild !== null && guild !== GUILD) return json({ message: "Unknown Guild", code: 10004 }, 404);
    alice.clan = guild === null
      ? null
      : { identity_guild_id: guild, identity_enabled: body.identity_enabled, tag: "CREW", badge: "crew" };
    const wire = { ...wireUser(users.alice), premium_type: nitro ? 2 : 0 };
    dispatch("USER_UPDATE", wire);
    return json(wire);
  }
  if (method === "PATCH" && path === "/users/@me/profile") {
    const body: any = await req.json().catch(() => ({}));
    if (typeof body.pronouns === "string" && body.pronouns.length > 40) return tooLong("pronouns", 40);
    if (typeof body.bio === "string" && body.bio.length > 190) return tooLong("bio", 190);
    if (body.banner && !nitro) return premiumRequired("banner");
    if ("banner" in body) {
      const kept = body.banner === null ? { hash: null } : keepPicture(body.banner);
      if ("error" in kept) return json({ message: "Invalid Form Body", code: 50035, errors: { banner: { _errors: [{ code: "IMAGE_INVALID", message: kept.error }] } } }, 400);
      aliceProfile.banner = kept.hash;
    }
    if ("accent_color" in body) {
      const colour = body.accent_color;
      if (colour !== null && !(Number.isInteger(colour) && colour >= 0 && colour <= 0xffffff)) {
        return json({ message: "Invalid Form Body", code: 50035, errors: { accent_color: { _errors: [{ code: "NUMBER_TYPE_COERCE", message: "Value is not int." }] } } }, 400);
      }
      aliceProfile.accent_color = colour;
    }
    if (typeof body.pronouns === "string" || body.pronouns === null) aliceProfile.pronouns = body.pronouns ?? "";
    if (typeof body.bio === "string" || body.bio === null) aliceProfile.bio = body.bio ?? "";
    dispatch("USER_UPDATE", {
      ...wireUser(users.alice),
      banner: aliceProfile.banner,
      accent_color: aliceProfile.accent_color,
      premium_type: nitro ? 2 : 0,
    });
    return json(aliceProfile);
  }

  // Alice's own profile in "Server": banner, bio and pronouns, as the
  // per-server profile editor sends them; see "Server members" above.
  if (method === "PATCH" && (m = path.match(/^\/guilds\/(\d+)\/profile\/@me$/))) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    const body: any = await req.json().catch(() => ({}));
    const profile = serverProfile(ALICE);
    if (typeof body.pronouns === "string" && body.pronouns.length > 40) return tooLong("pronouns", 40);
    if (typeof body.bio === "string" && body.bio.length > 190) return tooLong("bio", 190);
    if (body.bio && !nitro) return premiumRequired("bio");
    if (body.banner && !nitro) return premiumRequired("banner");
    let banner: string | null | undefined;
    if ("banner" in body) {
      const kept = body.banner === null ? { hash: null } : keepPicture(body.banner);
      if ("error" in kept) return json({ message: "Invalid Form Body", code: 50035, errors: { banner: { _errors: [{ code: "IMAGE_INVALID", message: kept.error }] } } }, 400);
      banner = kept.hash;
    }
    if (typeof body.pronouns === "string" || body.pronouns === null) profile.pronouns = body.pronouns ?? "";
    if (typeof body.bio === "string" || body.bio === null) profile.bio = body.bio ?? "";
    if (banner !== undefined) profile.banner = banner;
    return json(guildMemberProfile(ALICE));
  }

  return null;
}
