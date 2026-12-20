// "Server"'s channels and what tests changed in them.
import { FORUM, GENERAL, GUILD } from "../base/config.ts";
import { messages } from "../chat/messages.ts";
import { threads } from "../chat/threads.ts";
import { FORUM_TAGS, forumRequiresTag } from "../chat/forum.ts";
import { generalTopic } from "../gateway/gateway.ts";

/** A channel of "Server" as Discord sends it. */
export function guildChannel(id: string, name: string, type: number, position: number, parent: string | null, guild = GUILD) {
  return {
    id,
    type,
    name,
    position,
    parent_id: parent,
    guild_id: guild,
    flags: 0,
    permission_overwrites: [] as unknown[],
    ...(type === 0
      ? { topic: (id === GENERAL ? generalTopic : null) as string | null, nsfw: false, rate_limit_per_user: 0, last_message_id: messages.get(id)?.at(-1)?.id ?? null }
      : {}),
    ...(type === 2 ? { bitrate: 64000, user_limit: 0, rtc_region: null as string | null, last_message_id: null } : {}),
    ...(type === 15 ? forumFields() : {}),
  };
}

/** What #ideas has as a forum, as Discord gives a forum channel. */
function forumFields() {
  const posts = [...threads.values()].filter((thread) => thread.parent === FORUM);
  return {
    // REQUIRE_TAG, as /_control/forum-require-tag sets it.
    flags: forumRequiresTag ? 16 : 0,
    topic: "One idea per post. Search before posting." as string | null,
    nsfw: false, rate_limit_per_user: 0, default_thread_rate_limit_per_user: 0,
    // A forum's newest message is its newest post.
    last_message_id: posts.map((thread) => thread.id).sort((a, b) => (BigInt(a) > BigInt(b) ? 1 : -1)).at(-1) ?? null,
    available_tags: FORUM_TAGS,
    default_reaction_emoji: { emoji_id: null, emoji_name: "👍" },
    default_sort_order: null, default_forum_layout: 1, default_tag_setting: "match_some",
    default_auto_archive_duration: 4320, template: "",
  };
}

export type GuildChannel = ReturnType<typeof guildChannel>;

export const voiceRegions = [
  { id: "rotterdam", name: "Rotterdam", optimal: true, deprecated: false, custom: false },
  { id: "us-east", name: "US East", optimal: false, deprecated: false, custom: false },
];

// Channels and categories of "Server" made, changed and deleted through the
// API: POST /guilds/{id}/channels, PATCH and DELETE /channels/{id}.
export const madeChannels = new Map<string, GuildChannel>();

export const channelEdits = new Map<string, Partial<GuildChannel>>();

export const deletedChannels = new Set<string>();

// Each body of PATCH /guilds/{id}/channels, for GET /_control/channel-moves.
export const channelMoves: unknown[] = [];

// Each PUT and DELETE on /users/@me/relationships/{id}, with the type its
// body gave and the location its X-Context-Properties named, for GET
// /_control/relationship-changes.
export const relationshipChanges: { method: string; user: string; type: number | null; location: string }[] = [];

// Each group DM Alice left, with the `silent` query DELETE /channels/{id}
// sent, or null, for GET /_control/group-leaves.
export const groupLeaves: { channel: string; silent: string | null }[] = [];

// Whether Alice left "Server"; see DELETE /users/@me/guilds/{id}.
export let leftServer = false;
export function setLeftServer<T extends typeof leftServer>(value: T): T {
  leftServer = value;
  return value;
}
