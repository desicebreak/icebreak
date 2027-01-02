// Stream previews, the soundboard, collectibles, profiles and opening DMs.
import { ALICE, BEA, GUILD, nitro, PROFILE_FRAME, SECOND_TOKEN, world } from "../base/config.ts";
import { userById, users, type User } from "../base/users.ts";
import { joinSound } from "../base/settings.ts";
import { snowflake } from "../base/ids.ts";
import { profileEffects, wireUser } from "../base/looks.ts";
import { empty, json, notFound } from "../base/http.ts";
import { fullProfile } from "./profile_tabs.ts";
import { badgeReads, IRONCLAD_ICON, setBadgeReads, wireProfile } from "../chat/profiles.ts";
import { messages, privates, wirePrivate, type Private } from "../chat/messages.ts";
import { voice } from "../voice/voice_state.ts";
import { dispatch } from "../gateway/gateway.ts";
import { alicePermissionsIn } from "../guild/permissions.ts";
import {
  activityMetadataReads,
  BOB_SESSION,
  FACTORIO,
  FACTORIO_BUTTONS,
  setActivityMetadataReads,
} from "../guild/presence.ts";
import { previews } from "../voice/voice_types.ts";
import {
  customCallSounds,
  DEFAULT_SOUNDS,
  playSound,
  serverSounds,
  soundboardSends,
  type SoundboardSound,
} from "../voice/soundboard.ts";
import { statusBot } from "../app/external.ts";
import { guild } from "../guild/guild_wire.ts";

export async function soundboardProfilesRoutes(req: Request, path: string, origin: string, url: URL, method: string, login: string | null, where: () => string | undefined): Promise<Response | null> {
  let m: RegExpMatchArray | null;

  // A live stream's preview, from its streamer: a JPEG as a data URI.
  if (method === "POST" && (m = path.match(/^\/streams\/([^/]+)\/preview$/))) {
    const stream = decodeURIComponent(m[1]!);
    if (!stream.endsWith(`:${ALICE}`)) return json({ message: "Missing Access", code: 50001 }, 403);
    const body: any = await req.json();
    const prefix = "data:image/jpeg;base64,";
    const thumbnail = String(body.thumbnail ?? "");
    const jpeg = thumbnail.startsWith(prefix) ? Buffer.from(thumbnail.slice(prefix.length), "base64") : Buffer.alloc(0);
    previews.push({ stream, bytes: jpeg.length, jpeg: jpeg[0] === 0xff && jpeg[1] === 0xd8 });
    return new Response(null, { status: 204 });
  }

  if (method === "GET" && path === "/soundboard-default-sounds") return json(DEFAULT_SOUNDS);

  if (method === "GET" && (m = path.match(/^\/guilds\/(\d+)\/soundboard-sounds$/))) {
    const items = m[1] === GUILD
      ? serverSounds.map((sound) => ({
          ...sound,
          user: Object.values(users).find((u) => u.id === sound.user_id) ?? users.alice,
        }))
      : [];
    return json({ items });
  }
  if (method === "POST" && (m = path.match(/^\/guilds\/(\d+)\/soundboard-sounds$/))) {
    const body: any = await req.json();
    const added: SoundboardSound = {
      sound_id: String(1400000000000000400n + BigInt(serverSounds.length)),
      name: String(body.name ?? "Sound"),
      volume: typeof body.volume === "number" ? body.volume : 1,
      emoji_id: body.emoji_id ?? null,
      emoji_name: body.emoji_name ?? null,
      guild_id: m[1]!,
      user_id: ALICE,
      available: true,
    };
    if (m[1] === GUILD) serverSounds.push(added);
    dispatch("GUILD_SOUNDBOARD_SOUND_CREATE", added);
    return json({ ...added, user: users.alice }, 201);
  }
  if (method === "PATCH" && (m = path.match(/^\/guilds\/(\d+)\/soundboard-sounds\/(\d+)$/))) {
    const body: any = await req.json();
    const found = serverSounds.find((sound) => sound.sound_id === m![2] && sound.guild_id === m![1]);
    if (!found) return notFound("Unknown Sound", 10097);
    if (typeof body.name === "string") found.name = body.name;
    if (typeof body.volume === "number") found.volume = body.volume;
    if ("emoji_id" in body) found.emoji_id = body.emoji_id;
    if ("emoji_name" in body) found.emoji_name = body.emoji_name;
    dispatch("GUILD_SOUNDBOARD_SOUND_UPDATE", found);
    return json({
      ...found,
      user: Object.values(users).find((u) => u.id === found.user_id) ?? users.alice,
    });
  }
  if (method === "DELETE" && (m = path.match(/^\/guilds\/(\d+)\/soundboard-sounds\/(\d+)$/))) {
    const index = serverSounds.findIndex((sound) => sound.sound_id === m![2] && sound.guild_id === m![1]);
    if (index === -1) return notFound("Unknown Sound", 10097);
    serverSounds.splice(index, 1);
    dispatch("GUILD_SOUNDBOARD_SOUND_DELETE", { guild_id: m[1], sound_id: m[2] });
    return new Response(null, { status: 204 });
  }

  // Playing a sound: only in the call Alice is in, neither deafened nor
  // muted by the server; a server's sound only in its own channels, unless
  // she has Nitro and may use other servers' sounds there.
  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/send-soundboard-sound$/))) {
    const body: any = await req.json();
    soundboardSends.push({ channel: m[1], ...body });
    const state = voice.get(ALICE);
    if (state?.channel !== m[1] || state.self_deaf || state.deaf || state.mute) {
      return json({ message: "Missing Permissions", code: 50013 }, 403);
    }
    const own = DEFAULT_SOUNDS.find((sound) => sound.sound_id === body.sound_id && body.source_guild_id === undefined);
    const server = serverSounds.find((sound) => sound.sound_id === body.sound_id && sound.guild_id === body.source_guild_id);
    if (!own && !server) return notFound("Unknown Sound", 10097);
    if (server && server.guild_id !== state.guild && !nitro) return json({ message: "Missing Permissions", code: 50013 }, 403);
    const channel = state.guild ? guild().channels.find((found: any) => found.id === m![1]) : undefined;
    const needed = (1n << 21n) | (1n << 42n);
    if (channel && (alicePermissionsIn(channel) & needed) !== needed) return json({ message: "Missing Permissions", code: 50013 }, 403);
    playSound(ALICE, (own ?? server)!);
    return new Response(null, { status: 204 });
  }

  // A join sound: Alice's, from her settings, played to the call she has
  // just joined, which needs Nitro and isn't a stage's.
  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/custom-call-sounds$/))) {
    const body: any = await req.json();
    customCallSounds.push({ channel: m[1], ...body });
    const state = voice.get(ALICE);
    if (state?.channel !== m[1] || !nitro) return json({ message: "Missing Permissions", code: 50013 }, 403);
    const [id, from] = joinSound(state.guild ?? null) ?? [];
    const sound = [...DEFAULT_SOUNDS, ...serverSounds]
      .find((found) => found.sound_id === id && BigInt(found.guild_id ?? 0) === from);
    if (sound) {
      dispatch("VOICE_CHANNEL_EFFECT_SEND", {
        channel_id: state.channel, guild_id: state.guild ?? undefined, user_id: ALICE,
        sound_id: sound.sound_id, sound_volume: sound.volume,
        emoji: sound.emoji_name ? { id: sound.emoji_id, name: sound.emoji_name } : null,
        animation_type: body.animation_type, animation_id: body.animation_id,
      });
    }
    return new Response(null, { status: 204 });
  }

  // The shop's product for a profile effect, whose layers Discord's client
  // lays over a profile card: an intro that plays once, and a loop.
  if (method === "GET" && path === `/collectibles-products/${PROFILE_FRAME}`) {
    return json({
      sku_id: PROFILE_FRAME, store_listing_id: "2", type: 3, name: "Brass", summary: "A brass frame",
      items: [{
        type: 3, sku_id: PROFILE_FRAME, label: "A brass frame", inner_width: 1200,
        overflow_top: 304, overflow_bottom: 212, overflow_horizontal: 56,
        layers: [
          { id: "1", type: "staple", order: "front", anchor: "top" },
          { id: "2", type: "border", order: "back", anchor: "center" },
        ],
      }],
    });
  }
  if (method === "GET" && (m = path.match(/^\/collectibles-products\/(\d+)$/))) {
    const sku = m[1]!;
    if (!profileEffects.has(sku)) return notFound("Unknown Collectibles Product", 10000);
    const layer = (name: string) => `${url.origin}/assets/profile_effects/${sku}/${name}.png`;
    return json({
      sku_id: sku, store_listing_id: "1", type: 1, name: "Petals", summary: "Falling petals", premium_type: 2,
      items: [
        { type: 1, sku_id: sku, title: "Petals", description: "Falling petals", accessibilityLabel: "Falling petals",
          animationType: 1, thumbnailPreviewSrc: layer("thumbnail"), reducedMotionSrc: layer("reduced"),
          staticFrameSrc: layer("still"),
          effects: [
            { src: layer("intro"), loop: false, height: 880, width: 450, duration: 2000, start: 0, loopDelay: 0,
              position: { x: 0, y: 0 }, zIndex: 101, randomizedSources: [] },
            { src: layer("loop"), loop: true, height: 880, width: 450, duration: 3000, start: 1500, loopDelay: 1000,
              position: { x: 0, y: 20 }, zIndex: 102, randomizedSources: [] },
          ] },
      ],
    });
  }

  if (method === "GET" && (m = path.match(/^\/users\/(\d+|@me)\/profile$/))) {
    const id = m[1] === "@me" ? ALICE : m[1]!;
    const user = userById.get(id) ?? (id === statusBot.id ? statusBot : undefined);
    if (!user) return notFound("Unknown User", 10013);
    return json(fullProfile(user.id, wireProfile(user, url.searchParams.get("guild_id"), origin)));
  }

  // The levels of someone's badges, as the client asks for them to fill a
  // badge's tooltip: Bob has played for 1,816 hours, "Eisern".
  if (method === "GET" && (m = path.match(/^\/users\/(\d+)\/badges$/))) {
    if (!userById.get(m[1]!)) return notFound("Unknown User", 10013);
    setBadgeReads(badgeReads + (1));
    return json({
      badges:
        m[1] === users.bob.id
          ? [
              {
                badge_id: 20,
                name: "Spielzeit",
                info_label: "1.816 Stunden gespielt",
                owned: true,
                simple_icon_url: origin + IRONCLAD_ICON,
                complex_icon_static_url: origin + "/assets/content/d7a2df844cda56877b016e667f2fecead85a65c68a1487d4b2f94300d9d20f71.svg",
                current_tier: "ironclad",
                tiers: [
                  { key: "casual", name: "Locker", owned: true, complex_icon_static_url: origin + "/assets/content/1f9d42f34184814a137e40b0de83e2cac0ae44d83531777b9369d2e2a6ddfeb3.svg" },
                  { key: "ironclad", name: "Eisern", owned: true, simple_icon_url: origin + IRONCLAD_ICON, complex_icon_static_url: origin + "/assets/content/d7a2df844cda56877b016e667f2fecead85a65c68a1487d4b2f94300d9d20f71.svg" },
                ],
              },
            ]
          : [],
    });
  }

  // The addresses behind someone's Rich Presence buttons, as the client asks
  // for them on a click: Bob's Factorio has both, anything else none.
  if (method === "GET" && (m = path.match(/^\/users\/(\d+)\/sessions\/([^/]+)\/activities\/([^/]+)\/metadata$/))) {
    if (!userById.get(m[1]!)) return notFound("Unknown User", 10013);
    setActivityMetadataReads(activityMetadataReads + (1));
    if (m[1] === users.bob.id && m[2] === BOB_SESSION && m[3] === FACTORIO) {
      return json({ button_urls: FACTORIO_BUTTONS });
    }
    return empty();
  }

  // Opening a DM finds the one Alice has with them, or starts one; with
  // several people, it makes a group.
  if (method === "POST" && path === "/users/@me/channels") {
    const body: any = await req.json();
    if ((body.recipients?.length ?? 0) > 1) {
      const people = (body.recipients as unknown[]).map((id) => userById.get(String(id)));
      if (people.some((user) => !user) || people.length > 9) return json({ message: "Invalid Recipient(s)", code: 50033 }, 400);
      const id = snowflake(Date.now(), 78);
      const channel: Private = { type: 3, recipients: people as User[] };
      privates.set(id, channel);
      messages.set(id, []);
      dispatch("CHANNEL_CREATE", wirePrivate(id, channel, "objects"));
      return json(wirePrivate(id, channel, "objects"));
    }
    const user = userById.get(String(body.recipients?.[0]));
    if (!user || (body.recipients?.length ?? 0) !== 1) return json({ message: "Invalid Recipient(s)", code: 50033 }, 400);
    const known = [...privates].find(([, channel]) => channel.type === 1 && channel.recipients[0] === user);
    if (known) return json(wirePrivate(known[0], known[1], "objects"));
    const id = snowflake(Date.now(), 77);
    const channel: Private = { type: 1, recipients: [user] };
    privates.set(id, channel);
    messages.set(id, []);
    dispatch("CHANNEL_CREATE", wirePrivate(id, channel, "objects"));
    return json(wirePrivate(id, channel, "objects"));
  }

  if (method === "GET" && path === "/users/@me") {
    if (login === SECOND_TOKEN) return json({ ...wireUser(BEA), email: "bea@example.org", verified: true });
    return json({ ...wireUser(users.alice), email: world?.email ?? "alice@example.org", verified: true });
  }

  return null;
}
