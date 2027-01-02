// `--env`: the content of an environment in place of the fixture.
import {
  parseColor,
  parseTime,
  readMedia,
  readRecording,
  type CustomStatus,
  type Env,
  type Message as EnvMessage,
  type Server,
  type Status,
  type Unread,
} from "../../fake_discord_env.ts";
import { readFileSync } from "node:fs";
import { basename, resolve } from "node:path";
import { ALICE, nitro, setNitro, world } from "../base/config.ts";
import { relationships, userById, users, type User } from "../base/users.ts";
import { protoBytes, protoFixed64, setSettings, settings, settingsOf, text } from "../base/settings.ts";
import { JOINED_AT, snowflake } from "../base/ids.ts";
import { collectiblesOf, wireUser } from "../base/looks.ts";
import { crc32 } from "../base/images.ts";
import { member, uploadedPictures } from "../chat/members.ts";
import { guildMemberProfile } from "../chat/profiles.ts";
import { addFile, files, scaled } from "../chat/files.ts";
import { byId, lastId, messages, post, privates, setLastId, type Message } from "../chat/messages.ts";
import { threads } from "../chat/threads.ts";
import { streamKey, streams, voice, wireVoiceState } from "../voice/voice_state.ts";
import { dispatch } from "../gateway/gateway.ts";
import { serverRoles } from "../guild/permissions.ts";
import { expressions, wireEmoji, wireSticker, type ServerEmoji, type ServerSticker } from "../guild/expressions.ts";
import { guildChannel, type GuildChannel } from "../guild/channels.ts";
import { presences } from "../guild/presence.ts";
import { annexB, ivf } from "../voice/recordings.ts";
import { recordings } from "../voice/streaming.ts";
import { pins } from "../seed/history.ts";
import { readStates } from "../seed/read_state.ts";

// --- Environments -------------------------------------------------------------
// With --env, the fixture made above is emptied and the env's content fills
// the same stores: people in userById, history through post(), DMs in
// privates, attachments through addFile(), pictures in uploadedPictures for
// the CDN, voice states and streams. Its servers are plain objects, as the
// fillers are, in `world`, which READY, member lists, op 8 and op 37 use in
// place of "Server". See testing/fake_discord_env.ts for the format.

type EnvServer = {
  id: string;
  name: string;
  icon: string | null;
  owner: string;
  roles: (typeof serverRoles)[number][];
  channels: GuildChannel[];
  /** Its members by user id: their roles' ids and nickname. */
  members: Map<string, { roles: string[]; nick: string | null }>;
  emojis: ServerEmoji[];
  stickers: ServerSticker[];
};

export type World = {
  guilds: EnvServer[];
  byId: Map<string, EnvServer>;
  /** Each server's channels' server, by channel id. */
  channelGuild: Map<string, EnvServer>;
  email: string;
  profiles: Map<string, { bio: string; pronouns: string; banner: string | null; accent_color: number | null }>;
  /** What viewers of a stream are sent, by stream key, when the env gave a video. */
  recordings: Map<string, typeof recordings & { fps?: number }>;
};

const ENV_IDS = 1_450_000_000_000_000_000n;

/** The controls that make sense in any env: those that report, or act on
 *  the account's own session and calls. The rest name the fixture's people
 *  and channels. */
export const GENERIC_CONTROLS = new Set([
  "media-requests", "cdn-faults", "history", "forwards", "forward-misses", "gif-selects", "nitro", "profile", "profile-reset", "server-profile", "health", "presence", "logouts",
  "voice-identifies", "voice-primes", "voice-changes", "call-audio", "call-video", "voice-link", "voice-drop", "voice-move", "voice-kick",
  "stream-move", "sessions", "other-session", "cookies", "list-requests", "audit-log", "slow", "gateway-reconnect", "qr-scan",
  "qr-confirm", "qr-captcha", "qr-cancel", "qr-expire",
  "password-login", "password-login-email", "password-logins", "voice-audio", "video", "stream-codec", "stream-jitter",
  "drop-stream-codec-update", "reactor-pages",
  "reactor-removals", "thread-searches", "thread-creates", "thread-members", "typed", "acks", "invites",
  "invite-joins", "invite-captcha", "invite-form", "event-interest", "gift-redeems", "oauth-authorizations", "mfa", "soundboard-sends", "custom-call-sounds",
]);

/** A status's emoji as the env gives it, Unicode or `<:name:id>`, as Discord sends it. */
function statusEmoji(emoji: string): { name: string; id: string | null; animated?: boolean } {
  const custom = /^<(a?):(\w+):(\d+)>$/.exec(emoji);
  if (!custom) return { name: emoji, id: null };
  return { name: custom[2]!, id: custom[3]!, ...(custom[1] ? { animated: true } : {}) };
}

/** A presence as the env describes it. */
function envPresence(person: { status?: Status; playing?: string; customStatus?: CustomStatus; mobile?: boolean }) {
  const status = person.status ?? "online";
  const custom = person.customStatus;
  return {
    status,
    activities: [
      ...(custom
        ? [{ type: 4, name: "Custom Status", ...(custom.text ? { state: custom.text } : {}), ...(custom.emoji ? { emoji: statusEmoji(custom.emoji) } : {}) }]
        : []),
      ...(person.playing ? [{ type: 0, name: person.playing }] : []),
    ],
    ...(person.mobile ? { client_status: { mobile: status } } : {}),
  };
}

export function applyEnv({ env, dir }: { env: Env; dir: string }): World {
  const now = Date.now();
  let ids = 0n;
  const newId = () => (ENV_IDS + ids++).toString();
  for (const store of [messages, byId, privates, files, scaled, relationships, readStates, voice, streams, pins, threads, userById]) {
    store.clear();
  }
  for (const id of Object.keys(presences)) delete presences[id];
  setLastId(0n);

  /** A picture file as a CDN hash; `fallback` without a file, null for none. */
  const pictureHash = (path: string | null | undefined, fallback: string | null) => {
    if (path === null) return null;
    if (path === undefined) return fallback;
    const media = readMedia(dir, path);
    const hash = `env${crc32(media.data).toString(16).padStart(8, "0")}`;
    uploadedPictures.set(hash, { type: media.contentType, data: media.data });
    return hash;
  };

  const me = env.me ?? {};
  Object.assign(users.alice, {
    username: me.username ?? users.alice.username,
    global_name: me.name ?? me.username ?? users.alice.global_name,
    avatar: pictureHash(me.avatar, users.alice.avatar),
    decoration: undefined,
    nameplate: undefined,
    style: undefined,
    effect: undefined,
    ...collectiblesOf(me),
  });
  userById.set(ALICE, users.alice);
  setNitro(me.nitro ?? nitro);
  presences[ALICE] = envPresence(me);
  // Her status and custom status, as her settings keep them.
  const custom = me.customStatus;
  const status = new Uint8Array([
    ...(me.status ? protoBytes(1, protoBytes(1, text(me.status === "offline" ? "invisible" : me.status))) : []),
    ...(custom
      ? protoBytes(2, new Uint8Array([
          ...(custom.text ? protoBytes(1, text(custom.text)) : []),
          ...(custom.emoji ? (({ name, id }) => [
            ...(id ? protoFixed64(2, BigInt(id)) : []), ...protoBytes(3, text(name)),
          ])(statusEmoji(custom.emoji)) : []),
        ]))
      : []),
  ]);
  setSettings(Buffer.from(status.length ? protoBytes(11, status) : new Uint8Array()).toString("base64"));

  const byKey = new Map<string, User>([["me", users.alice]]);
  const profiles: World["profiles"] = new Map();
  for (const person of env.people ?? []) {
    if (byKey.has(person.key)) throw new Error(`env: two people are "${person.key}"`);
    const username = person.username ?? person.key;
    const user: User = {
      id: newId(), username, global_name: person.name ?? username, avatar: pictureHash(person.avatar, `${person.key}1`),
      ...(person.bot ? { bot: true } : {}),
      ...collectiblesOf(person),
    };
    byKey.set(person.key, user);
    userById.set(user.id, user);
    presences[user.id] = envPresence(person);
    if (person.relationship) relationships.set(user.id, { friend: 1, blocked: 2, incoming: 3, outgoing: 4 }[person.relationship]);
    profiles.set(user.id, {
      bio: person.bio ?? "", pronouns: person.pronouns ?? "", banner: pictureHash(person.banner, null),
      accent_color: person.accentColor ? parseColor(person.accentColor) : null,
    });
  }
  const who = (key: string) => {
    const user = byKey.get(key);
    if (!user) throw new Error(`env: nobody is "${key}"`);
    return user;
  };

  // Each channel's messages, posted once all are known, oldest first, so
  // their ids follow their times.
  const pending: { channel: string; server?: EnvServer; spec: EnvMessage; ms: number }[] = [];
  const unread = new Map<string, Unread & { dm: boolean }>();
  const queue = (channel: string, list: EnvMessage[] = [], read: Unread & { dm: boolean }, server?: EnvServer) => {
    messages.set(channel, []);
    unread.set(channel, read);
    let ms = now - (list.length + 1) * 60_000;
    for (const spec of list) {
      ms = spec.at ? parseTime(spec.at, now) : ms + 60_000;
      pending.push({ channel, server, spec, ms });
    }
  };

  for (const dm of env.dms ?? []) {
    const id = newId();
    privates.set(id, { type: 1, recipients: [who(dm.with)] });
    queue(id, dm.messages, { ...dm, dm: true });
  }
  for (const group of env.groups ?? []) {
    const id = newId();
    privates.set(id, { type: 3, recipients: group.with.map(who), ...(group.name ? { name: group.name } : {}) });
    queue(id, group.messages, { ...group, dm: true });
  }

  // Their pictures are served as those uploaded to "Server" are.
  const expressionsOf = (spec: Server, user: string) => {
    const kept = (path: string) => {
      const id = newId();
      const data = new Uint8Array(readFileSync(resolve(dir, path)));
      const [name, extension] = [basename(path).replace(/\.[^.]+$/, ""), path.split(".").pop()!.toLowerCase()];
      expressions.pictures.set(id, { type: extension === "json" ? "application/json" : `image/${extension}`, data });
      return { id, name, extension, user };
    };
    return {
      emojis: (spec.emojis ?? []).map(kept).map(({ extension, ...emoji }) => ({ ...emoji, animated: extension !== "png" })),
      stickers: (spec.stickers ?? []).map(kept).map(({ extension, ...sticker }) => ({
        ...sticker, tags: "", description: "", format_type: { gif: 4, json: 3 }[extension] ?? 1,
      })),
    };
  };

  const channelGuild = new Map<string, EnvServer>();
  const recordingsByStream: World["recordings"] = new Map();
  const guilds = (env.servers ?? []).map((spec) => {
    const id = newId();
    const roles = [
      { ...serverRoles[0]!, id },
      ...(spec.roles ?? []).map((role, index, all) => ({
        id: newId(), name: role.name, permissions: role.permissions ?? "0", position: all.length - index,
        color: parseColor(role.color), hoist: !!role.hoist, managed: false, mentionable: !!role.mentionable, flags: 0,
      })),
    ];
    const owner = who(spec.owner ?? "me");
    const server: EnvServer = { id, name: spec.name, icon: pictureHash(spec.icon, null), owner: owner.id, roles, channels: [], members: new Map(), ...expressionsOf(spec, owner.id) };
    for (const entry of spec.members ?? []) {
      const member = typeof entry === "string" ? { who: entry } : entry;
      const held = (member.roles ?? []).map((name) => {
        const role = roles.find((role) => role.name === name);
        if (!role) throw new Error(`env: ${spec.name} has no role "${name}"`);
        return role.id;
      });
      server.members.set(who(member.who).id, { roles: held, nick: member.nick ?? null });
    }
    const join = (user: User) => {
      if (!server.members.has(user.id)) server.members.set(user.id, { roles: [], nick: null });
    };
    join(users.alice);
    join(owner);
    const channel = (made: NonNullable<typeof spec.channels>[number], position: number, parent: string | null) => {
      const channelId = newId();
      channelGuild.set(channelId, server);
      if (made.type === "voice") {
        server.channels.push(guildChannel(channelId, made.name, 2, position, parent, id));
        for (const seat of made.people ?? []) {
          const user = who(seat.who);
          join(user);
          voice.set(user.id, {
            guild: id, channel: channelId, self_mute: !!seat.mute, self_deaf: !!seat.deaf, session: `voice-${user.id}`,
            self_video: !!seat.video, self_stream: !!seat.stream, mute: !!seat.serverMute, deaf: !!seat.serverDeaf, suppress: !!seat.suppress,
          });
          if (!seat.stream) continue;
          const key = streamKey(id, channelId, user.id);
          streams.set(key, { viewers: new Set(), paused: false });
          if (typeof seat.stream === "string") {
            const recording = readRecording(dir, seat.stream);
            recordingsByStream.set(key, { vp8: ivf(recording.vp8), h264: annexB(recording.h264), fps: recording.fps });
          }
        }
        return;
      }
      server.channels.push(Object.assign(guildChannel(channelId, made.name, 0, position, parent, id), { topic: made.topic ?? null }));
      for (const message of made.messages ?? []) join(who(message.from));
      queue(channelId, made.messages, { ...made, dm: false }, server);
    };
    (spec.channels ?? []).forEach((made, index) => channel(made, index, null));
    (spec.categories ?? []).forEach((category, index) => {
      const categoryId = newId();
      server.channels.push(guildChannel(categoryId, category.name, 4, index, null, id));
      category.channels.forEach((made, position) => channel(made, position, categoryId));
    });
    // Her notifications follow the server's default: all messages.
    settingsOf(id).message_notifications = 3;
    return server;
  });

  // The text of a message: `<@key>`, `<#name>` and `<@&name>` as Discord's mentions.
  const mentions = (content: string, server?: EnvServer) =>
    content
      .replace(/<@([^\d&!>][^>]*)>/g, (_, key: string) => `<@${who(key).id}>`)
      .replace(/<#([^\d>][^>]*)>/g, (all, name: string) => {
        const found = server?.channels.find((channel) => channel.name === name && channel.type !== 4);
        return found ? `<#${found.id}>` : all;
      })
      .replace(/<@&([^\d>][^>]*)>/g, (all, name: string) => {
        const found = server?.roles.find((role) => role.name === name);
        return found ? `<@&${found.id}>` : all;
      });
  const named = new Map<string, Message>();
  let attached = 0;
  for (const { channel, server, spec, ms } of pending.sort((a, b) => a.ms - b.ms)) {
    const files = (spec.files ?? []).map((entry) => {
      const { path, name, spoiler } = typeof entry === "string" ? { path: entry, name: undefined, spoiler: false } : entry;
      const media = readMedia(dir, path);
      const filename = `${spoiler ? "SPOILER_" : ""}${name ?? basename(path)}`;
      const poster = media.poster;
      return addFile({
        id: snowflake(ms, 1 + (attached++ % 4000)), channel, filename, contentType: media.contentType, data: media.data,
        ...(media.width ? { width: media.width, height: media.height } : {}),
        ...(poster ? { draw: () => poster } : {}),
      });
    });
    const reply = spec.reply === undefined ? undefined : named.get(`${channel}:${spec.reply}`)?.id;
    if (spec.reply !== undefined && !reply) throw new Error(`env: no message "${spec.reply}" before its reply`);
    const message = post(channel, who(spec.from), mentions(spec.text ?? "", server), ms, { files, ...(reply ? { reply } : {}) });
    if (spec.id) named.set(`${channel}:${spec.id}`, message);
    for (const reaction of spec.reactions ?? []) {
      message.reactions.push({ name: reaction.emoji, id: null, users: new Set(reaction.by.map((key) => who(key).id)) });
    }
    if (spec.pinned) pins.set(channel, [{ message, at: ms }, ...(pins.get(channel) ?? [])]);
  }

  // What she has read: all but each channel's `unread` newest messages.
  for (const [channel, read] of unread) {
    const list = messages.get(channel)!;
    if (list.length === 0) continue;
    const count = Math.min(read.unread ?? 0, list.length);
    const last = count < list.length ? list[list.length - 1 - count]!.id : (BigInt(list[0]!.id) - 1n).toString();
    readStates.set(channel, { last, mentions: read.mentions ?? (read.dm ? count : 0) });
  }

  return {
    guilds,
    byId: new Map(guilds.map((server) => [server.id, server])),
    channelGuild,
    email: me.email ?? `${users.alice.username}@example.org`,
    profiles,
    recordings: recordingsByStream,
  };
}

/** An env server as READY lists it, and invites name it. */
export function envGuild(server: EnvServer) {
  const channels = server.channels.map((channel) =>
    channel.type === 0 ? { ...channel, last_message_id: messages.get(channel.id)?.at(-1)?.id ?? null } : channel,
  );
  return {
    id: server.id,
    properties: {
      id: server.id, name: server.name, owner_id: server.owner, icon: server.icon, banner: null, splash: null,
      description: null, features: [], preferred_locale: "en-US", verification_level: 0, default_message_notifications: 0,
      explicit_content_filter: 0, mfa_level: 0, nsfw_level: 0, premium_tier: 0,
      system_channel_id: channels.find((channel) => channel.type === 0)?.id ?? null, afk_channel_id: null, afk_timeout: 300,
    },
    channels,
    roles: server.roles,
    emojis: server.emojis.map((emoji) => wireEmoji(emoji)),
    stickers: server.stickers.map((sticker) => ({ ...wireSticker(sticker), guild_id: server.id })),
    threads: [],
    stage_instances: [],
    guild_scheduled_events: [],
    activity_instances: [],
    member_count: server.members.size,
    joined_at: JOINED_AT,
    large: false,
    lazy: true,
    premium_subscription_count: 0,
    data_mode: "full",
    version: 1,
  };
}

/** A member of a server as events carry it: of an env server, with its roles
 *  and nickname, else of "Server". */
export function memberIn(guild: string | null | undefined, user: User) {
  const server = guild ? world?.byId.get(guild) : undefined;
  if (!server) return member(user);
  const held = server.members.get(user.id);
  return { ...member(user, held?.roles ?? []), nick: held?.nick ?? null, avatar: null, banner: null, communication_disabled_until: null };
}

/** An env server's member list, as Discord groups it: those online under
 *  their highest hoisted role, or Online, then everyone offline, each group
 *  by name. */
export function envMemberList(server: EnvServer, id: string) {
  const offline = (user: User) => (presences[user.id]?.status ?? "offline") === "offline";
  const name = (user: User) => server.members.get(user.id)?.nick ?? user.global_name ?? user.username;
  const people = [...server.members.keys()].map((user) => userById.get(user)!).sort((a, b) => name(a).localeCompare(name(b)));
  const hoisted = server.roles.filter((role) => role.hoist).sort((a, b) => b.position - a.position);
  const groupOf = (user: User) => {
    if (offline(user)) return "offline";
    const held = server.members.get(user.id)!.roles;
    return hoisted.find((role) => held.includes(role.id))?.id ?? "online";
  };
  const groups = [...hoisted.map((role) => role.id), "online", "offline"]
    .map((group) => ({ id: group, count: people.filter((user) => groupOf(user) === group).length }))
    .filter((group) => group.count > 0);
  const items = groups.flatMap((group) => [
    { group },
    ...people
      .filter((user) => groupOf(user) === group.id)
      .map((user) => ({ member: { ...memberIn(server.id, user), presence: { user: { id: user.id }, client_status: {}, ...presences[user.id] } } })),
  ]);
  return {
    guild_id: server.id,
    id,
    member_count: people.length,
    online_count: people.filter((user) => !offline(user)).length,
    groups,
    ops: [{ op: "SYNC", range: [0, 99], items }],
  };
}

/** Op 8 for an env server: members found by name, or these users. */
export function envMembersChunk(server: EnvServer, d: any) {
  const people = [...server.members.keys()].map((id) => userById.get(id)!);
  const query = typeof d.query === "string" ? d.query.toLowerCase() : undefined;
  const ids: string[] = d.user_ids ?? [];
  const found = query !== undefined
    ? people.filter((user) => [user.username, user.global_name].some((name) => name.toLowerCase().startsWith(query))).slice(0, d.limit || 100)
    : people.filter((user) => ids.includes(user.id));
  dispatch("GUILD_MEMBERS_CHUNK", {
    guild_id: server.id,
    members: found.map((user) => memberIn(server.id, user)),
    chunk_index: 0,
    chunk_count: 1,
    ...(query === undefined ? { not_found: ids.filter((id) => !found.some((user) => user.id === id)) } : {}),
    ...(d.nonce ? { nonce: d.nonce } : {}),
  });
}

/** READY_SUPPLEMENTAL for an env: each server's voice states and the
 *  members in them, and the presences of friends and people she has DMs
 *  with who aren't offline, as Discord sends them. */
export function envReadySupplemental(world: World) {
  const inVoice = (server: EnvServer) => [...voice].filter(([, state]) => state.guild === server.id);
  const known = new Set([
    ...[...relationships].filter(([, type]) => type === 1).map(([id]) => id),
    ...[...privates.values()].flatMap((channel) => channel.recipients.map((user) => user.id)),
  ]);
  return {
    guilds: world.guilds.map((server) => ({
      id: server.id,
      voice_states: inVoice(server).map(([user, state]) => {
        const { guild_id: _, ...wire } = wireVoiceState(user, state);
        return wire;
      }),
      embedded_activities: [],
      activity_instances: [],
    })),
    merged_members: world.guilds.map((server) =>
      inVoice(server).map(([id]) => {
        const { user: _, ...profile } = memberIn(server.id, userById.get(id)!);
        return profile;
      }),
    ),
    merged_presences: {
      guilds: world.guilds.map(() => []),
      friends: [...known].filter((id) => presences[id] && presences[id].status !== "offline").map((id) => ({ user_id: id, ...presences[id] })),
    },
    lazy_private_channels: [],
    disclose: [],
    game_invites: [],
  };
}

/** GET /users/{id}/profile in an env: the person's bio, pronouns, banner and
 *  colour, their member in an env server asked for, and the servers shared. */
export function envProfile(world: World, user: User, guild: string | null) {
  const profile = world.profiles.get(user.id) ?? { bio: "", pronouns: "", banner: null, accent_color: null };
  const server = guild ? world.byId.get(guild) : undefined;
  return {
    user: { ...wireUser(user), banner: profile.banner, accent_color: profile.accent_color, bio: profile.bio },
    user_profile: { ...profile, profile_effect: user.effect ? { id: user.effect, expires_at: null } : null },
    ...(server?.members.has(user.id)
      ? { guild_member_profile: guildMemberProfile(user.id, server.id), guild_member: { ...memberIn(server.id, user), bio: "" } }
      : {}),
    mutual_guilds: user.id === ALICE
      ? []
      : world.guilds
          .filter((server) => server.members.has(user.id))
          .map((server) => ({ id: server.id, nick: server.members.get(user.id)!.nick })),
    mutual_friends: [],
    badges: [],
    premium_type: null,
  };
}
