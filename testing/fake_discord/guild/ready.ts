// READY and READY_SUPPLEMENTAL.
import { ALICE, BEA, GUILD, nitro, world } from "../base/config.ts";
import { relationships, strangers, userById, users, wireRelationship } from "../base/users.ts";
import { settings, wireGuildSettings } from "../base/settings.ts";
import { wireUser } from "../base/looks.ts";
import { member, removed } from "../chat/members.ts";
import { privates, wirePrivate } from "../chat/messages.ts";
import { voice, wireVoiceState } from "../voice/voice_state.ts";
import type { Socket } from "../gateway/gateway.ts";
import { leftServer, voiceRegions } from "./channels.ts";
import { serverSettings } from "./guild.ts";
import { presences } from "./presence.ts";
import { envGuild, envReadySupplemental, memberIn } from "../app/env.ts";
import { guild } from "./guild_wire.ts";
import { fillerPeople } from "../seed/history.ts";
import { readStates } from "../seed/read_state.ts";
import { fillers } from "../seed/fillers.ts";

export function ready(ws: Socket, clientState?: {
  guild_versions?: Record<string, number>;
  highest_last_message_id?: string;
  read_state_version?: number;
  user_guild_settings_version?: number;
}) {
  const { user: _, ...alice } = member(users.alice);
  const own = (guild: string) => {
    const { user: _, ...mine } = memberIn(guild, users.alice);
    return mine;
  };
  const fullGuilds = world ? world.guilds.map(envGuild) : [...(leftServer ? [] : [guild()]), ...fillers];
  const guildVersions = clientState?.guild_versions ?? {};
  const highest = BigInt(clientState?.highest_last_message_id ?? "0");
  const guilds = fullGuilds.map((g: any) => {
    if (typeof g.version === "number" && guildVersions[g.id] === g.version) {
      return {
        id: g.id,
        version: g.version,
        data_mode: "partial",
        partial_updates: {},
        // As Discord: the channels with messages newer than the client knew.
        channel_updates: (g.channels ?? [])
          .filter((channel: any) => channel.last_message_id != null && BigInt(channel.last_message_id) > highest)
          .map((channel: any) => ({ id: channel.id, last_message_id: channel.last_message_id })),
        threads: g.threads ?? [],
        stage_instances: g.stage_instances ?? [],
        guild_scheduled_events: g.guild_scheduled_events ?? [],
        activity_instances: g.activity_instances ?? [],
        member_count: g.member_count,
        joined_at: g.joined_at,
        large: g.large ?? false,
        lazy: g.lazy ?? true,
        premium_subscription_count: g.premium_subscription_count ?? 0,
      };
    }
    return g;
  });
  const heldReads = clientState?.read_state_version ?? 0;
  // A version from another run of the fake says nothing about this one's.
  const partialReadState = heldReads > 0 && heldReads <= readStates.version;
  const partialGuildSettings = clientState?.user_guild_settings_version === 1;
  return {
    v: 9,
    geo_ordered_rtc_regions: voiceRegions.map((region) => region.id),
    user: {
      ...wireUser(ws.data.bea ? BEA : users.alice),
      email: ws.data.bea ? "bea@example.org" : world?.email ?? "alice@example.org",
      verified: true,
      mfa_enabled: serverSettings.alice_mfa,
      premium_type: nitro ? 2 : 0,
      flags: 0,
      bot: false,
      phone: null,
      locale: "en-US",
      nsfw_allowed: true,
    },
    users: (world ? [...userById.values()] : [...Object.values(users), ...Object.values(strangers), ...fillerPeople])
      .filter((user) => user.id !== ALICE)
      .map(wireUser),
    guilds,
    merged_members: world
      ? world.guilds.map((guild) => [own(guild.id)])
      : [...(leftServer ? [] : [[alice]]), ...fillers.map((filler) => [{ ...alice, roles: [filler.roles[1]!.id, filler.roles[4]!.id] }])],
    read_state: {
      entries: (partialReadState ? readStates.since(heldReads) : [...readStates]).map(([id, read]) => ({
        id,
        last_message_id: read.last,
        mention_count: read.mentions,
        last_pin_timestamp: "1970-01-01T00:00:00+00:00",
        flags: 0,
      })),
      partial: partialReadState,
      version: readStates.version,
    },
    user_guild_settings: {
      entries: partialGuildSettings
        ? []
        : [
            ...(world ? world.guilds.map((guild) => wireGuildSettings(guild.id)) : [wireGuildSettings(GUILD)]),
            wireGuildSettings("@me"),
          ],
      partial: partialGuildSettings,
      version: 1,
    },
    private_channels: [...privates].map(([id, channel]) => wirePrivate(id, channel, "ids")),
    relationships: [...relationships].map(([id, type]) => wireRelationship(id, type)),
    connected_accounts: [],
    guild_join_requests: [],
    experiments: [],
    guild_experiments: [],
    sessions: [
      {
        session_id: ws.data.session,
        status: "online",
        activities: [],
        active: true,
        client_info: { client: "web", os: "linux", version: 0 },
      },
    ],
    session_id: ws.data.session,
    session_type: "normal",
    resume_gateway_url: `${ws.data.origin.replace(/^http/, "ws")}`,
    auth_session_id_hash: "fake",
    country_code: "US",
    analytics_token: "fake",
    api_code_version: 1,
    user_settings_proto: settings,
    notification_settings: { flags: 0 },
    consents: { personalization: { consented: false } },
    tutorial: null,
    auth: {},
  };
}

export function readySupplemental() {
  if (world) return envReadySupplemental(world);
  const inServer = [...voice].filter(([, state]) => state.guild === GUILD);
  const inVoice = inServer.map(([id]) => id);
  if (leftServer) {
    return {
      guilds: [],
      merged_members: [],
      merged_presences: {
        guilds: [],
        friends: [users.bob, users.carol, users.dave].map((user) => ({ user_id: user.id, ...presences[user.id] })),
      },
      lazy_private_channels: [],
      disclose: [],
      game_invites: [],
    };
  }
  return {
    guilds: [
      {
        id: GUILD,
        voice_states: inServer.map(([userId, state]) => {
          const { guild_id: _, ...wire } = wireVoiceState(userId, state);
          return wire;
        }),
        embedded_activities: [],
        activity_instances: [],
      },
    ],
    merged_members: [
      inVoice.map((id) => {
        const { user: _, ...profile } = member(userById.get(id)!);
        return profile;
      }),
    ],
    merged_presences: {
      // Who in the server is around, Alice aside.
      guilds: [
        Object.values(users)
          .filter((user) => user.id !== ALICE && !removed.has(user.id) && presences[user.id]!.status !== "offline")
          .map((user) => ({ user_id: user.id, ...presences[user.id] })),
      ],
      friends: [users.bob, users.carol, users.dave].map((user) => ({ user_id: user.id, ...presences[user.id] })),
    },
    lazy_private_channels: [],
    disclose: [],
    game_invites: [],
  };
}
