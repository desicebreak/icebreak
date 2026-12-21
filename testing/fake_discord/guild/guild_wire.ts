// "Server" as the gateway and API send it.
import { ALICE, GUILD } from "../base/config.ts";
import { users } from "../base/users.ts";
import { JOINED_AT } from "../base/ids.ts";
import { threads, wireThread } from "../chat/threads.ts";
import { serverRoles } from "./permissions.ts";
import { expressions, extraEmojiSlots, wireEmoji, wireSticker } from "./expressions.ts";
import { incidents, mfa, serverSettings } from "./guild.ts";
import { scheduledEvent } from "../app/invites_events.ts";
import { guildChannels } from "./channel_list.ts";

export function guild() {
  const properties = {
    id: GUILD,
    name: serverSettings.name,
    owner_id: serverSettings.owner,
    icon: serverSettings.icon,
    banner: serverSettings.banner,
    splash: serverSettings.splash,
    description: serverSettings.description,
    features: serverSettings.features,
    preferred_locale: "en-US",
    verification_level: serverSettings.verification_level,
    default_message_notifications: serverSettings.default_message_notifications,
    explicit_content_filter: serverSettings.explicit_content_filter,
    mfa_level: mfa.on ? 1 : 0,
    nsfw_level: 0,
    premium_tier: serverSettings.premium_tier,
    premium_features: {
      features: [], additional_emoji_slots: extraEmojiSlots(), additional_sticker_slots: 0, additional_sound_slots: 0,
    },
    premium_progress_bar_enabled: serverSettings.premium_progress_bar_enabled,
    system_channel_id: serverSettings.system_channel_id,
    system_channel_flags: serverSettings.system_channel_flags,
    afk_channel_id: serverSettings.afk_channel_id,
    afk_timeout: serverSettings.afk_timeout,
    incidents_data: incidents(),
  };
  return {
    id: GUILD,
    properties,
    channels: guildChannels(),
    roles: serverRoles,
    emojis: expressions.emojis.map((emoji) => wireEmoji(emoji)),
    stickers: expressions.stickers.map((sticker) => wireSticker(sticker)),
    // A user account hears of the active threads it's in.
    threads: [...threads.values()].filter((thread) => thread.members.has(ALICE) && !thread.archived).map(wireThread),
    stage_instances: [],
    guild_scheduled_events: [scheduledEvent()],
    activity_instances: [],
    member_count: Object.keys(users).length,
    joined_at: JOINED_AT,
    large: false,
    lazy: true,
    premium_subscription_count: 0,
    data_mode: "full",
    version: 1,
  };
}
