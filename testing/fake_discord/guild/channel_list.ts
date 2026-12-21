// "Server"'s channel list, and leaving and rejoining it.
import { ALICES_ROOM, CATEGORY, CREATE_ROOM, FORUM, GENERAL, LOUNGE } from "../base/config.ts";
import { users } from "../base/users.ts";
import { member } from "../chat/members.ts";
import { dispatch } from "../gateway/gateway.ts";
import {
  channelEdits,
  deletedChannels,
  guildChannel,
  leftServer,
  madeChannels,
  setLeftServer,
  type GuildChannel,
} from "./channels.ts";
import { leadsRoom, leadsRoomMade, roomMade } from "../voice/rooms.ts";
import { guild } from "./guild_wire.ts";
import { rooms } from "../seed/history.ts";

/** Brings Alice back into "Server", with its GUILD_CREATE. */
export function rejoin() {
  setLeftServer(false);
  dispatch("GUILD_CREATE", {
    ...guild(),
    joined_at: new Date().toISOString(),
    members: [member(users.alice)],
    voice_states: [],
    presences: [],
    threads: [],
    stage_instances: [],
    guild_scheduled_events: [],
  });
}

/** "Server"'s channels as they are now. */
export function guildChannels(): GuildChannel[] {
  const channel = guildChannel;
  return [
    channel(CATEGORY, "Channels", 4, 0, null),
    channel(GENERAL, "general", 0, 0, CATEGORY),
    channel(FORUM, "ideas", 15, 1, CATEGORY),
    { ...channel(LOUNGE, "Lounge", 2, 1, CATEGORY), user_limit: 4 },
    channel(CREATE_ROOM, "Create Room", 2, 2, CATEGORY),
    ...(roomMade ? [channel(ALICES_ROOM, "Alice's room", 2, 3, CATEGORY)] : []),
    ...(leadsRoomMade ? [leadsRoom()] : []),
    ...rooms.map((id, n) => channel(id, `room-${n + 1}`, 0, 2 + n, CATEGORY)),
    ...madeChannels.values(),
  ]
    .filter((channel) => !deletedChannels.has(channel.id))
    .map((channel) => ({ ...channel, ...channelEdits.get(channel.id) }));
}
