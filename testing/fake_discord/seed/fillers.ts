// The filler servers and Alice's folders.
import "./voice.ts";
import { args, env, GUILD } from "../base/config.ts";
import { users } from "../base/users.ts";
import { protoBytes, setSettings, settings } from "../base/settings.ts";
import { bit, EVERYONE } from "../base/ids.ts";
import { messages } from "../chat/messages.ts";
import {
  FILLER_CHANNELS,
  FILLER_EMOJI,
  FILLER_ROLES,
  fillerChannels,
  fillerId,
  folderEntry,
} from "../guild/fillers.ts";

export const fillers = Array.from({ length: env ? 0 : Math.max(0, Number(args.servers) - 1) }, (_, index) => {
  const id = fillerId(index, 0);
  const role = (n: number) => fillerId(index, 300 + n);
  const channels = [];
  for (let n = 0; n < FILLER_CHANNELS; n++) {
    const category = fillerId(index, 900 + Math.floor(n / 10));
    if (n % 10 === 0) {
      channels.push({ id: category, type: 4, name: `Group ${n / 10 + 1}`, position: n / 10, parent_id: null, guild_id: id, flags: 0, permission_overwrites: [] });
    }
    const channel = fillerId(index, 1 + n);
    fillerChannels.set(channel, id);
    messages.set(channel, []);
    channels.push({
      id: channel,
      type: 0,
      name: `channel-${n + 1}`,
      position: n % 10,
      parent_id: category,
      guild_id: id,
      flags: 0,
      topic: null,
      nsfw: false,
      rate_limit_per_user: 0,
      last_message_id: null,
      permission_overwrites: [
        { id: role(n % FILLER_ROLES), type: 0, allow: String(bit(11)), deny: "0" },
        { id: role((n + 7) % FILLER_ROLES), type: 0, allow: "0", deny: String(bit(10)) },
      ],
    });
  }
  return {
    id,
    properties: { id, name: `Filler ${index + 2}`, owner_id: users.bob.id, icon: null, banner: null, premium_tier: index % 4 },
    channels,
    roles: [
      { id, name: "@everyone", permissions: String(EVERYONE), position: 0, color: 0, hoist: false, managed: false, mentionable: false, flags: 0 },
      ...Array.from({ length: FILLER_ROLES - 1 }, (_, n) => ({
        id: role(n + 1),
        name: `Role ${n + 1}`,
        permissions: "0",
        position: n + 1,
        color: (n * 2654435761) % 0xffffff,
        hoist: n % 5 === 0,
        managed: false,
        mentionable: n % 3 === 0,
        flags: 0,
      })),
    ],
    emojis: Array.from({ length: FILLER_EMOJI }, (_, n) => ({
      id: fillerId(index, 600 + n),
      name: `emoji_${n}`,
      animated: n % 7 === 0,
      available: true,
      managed: false,
      require_colons: true,
      roles: [],
    })),
    stickers: [],
    threads: [],
    stage_instances: [],
    guild_scheduled_events: [],
    activity_instances: [],
    member_count: 1000 + index,
    // Joined before "Server", so it lists first.
    joined_at: "2025-01-01T09:00:00.000000+00:00",
    large: true,
    lazy: true,
  };
});

export const fillerList = [...fillerChannels.keys()];

// --folders: "Server" on its own, then each folder, then the other servers
// on their own.
if (args.folders && !env) {
  const entry = folderEntry;
  const ids = fillers.map((filler) => filler.id);
  const size = Math.max(1, Number(args["folder-size"]));
  const list = [
    entry([GUILD]),
    entry(ids.slice(0, size), 1, "Games", 0xed4245),
    entry(ids.slice(size, size + 2), 2),
    ...ids.slice(size + 2).map((id) => entry([id])),
  ];
  const folders = new Uint8Array(list.flatMap((bytes) => [...bytes]));
  setSettings(Buffer.concat([Buffer.from(settings, "base64"), protoBytes(14, folders)]).toString("base64"));
}
