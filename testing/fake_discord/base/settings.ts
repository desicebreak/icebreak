// Alice's per-server notification settings and her protobuf settings blob.

// Alice's notification settings by server, "@me" for her DMs, as Discord
// keeps her user guild settings: the server's mute and level, which
// mentions call on her, whether muted channels hide, and each channel's and
// category's override, whose flags pin a channel to the top of her list
// (FAVORITED, 1 << 11) and follow it (OPT_IN_ENABLED, 1 << 12), and the
// server's own flags, which list only the channels she follows
// (OPT_IN_CHANNELS_ON, 1 << 14) in a Community server; POST /_control/guild
// `{"features": ["COMMUNITY"]}` makes "Server" one. PATCH
// /users/@me/guilds/{id}/settings changes them, or PATCH
// /users/@me/guilds/settings several servers' at once.
type MuteConfig = { end_time: string | null; selected_time_window: number };

type ChannelOverride = { muted: boolean; mute_config: MuteConfig | null; message_notifications: number; collapsed: boolean; flags: number };

type GuildSettings = {
  muted: boolean;
  mute_config: MuteConfig | null;
  message_notifications: number;
  suppress_everyone: boolean;
  suppress_roles: boolean;
  hide_muted_channels: boolean;
  overrides: Map<string, ChannelOverride>;
  flags: number;
};

const guildSettings = new Map<string, GuildSettings>();

export const settingsOf = (guild: string) => {
  let settings = guildSettings.get(guild);
  if (!settings) {
    settings = {
      muted: false,
      mute_config: null,
      // Her own level in "Server" is mentions; DMs use the default.
      message_notifications: guild === "@me" ? 3 : 1,
      suppress_everyone: false,
      suppress_roles: false,
      hide_muted_channels: false,
      overrides: new Map(),
      flags: 0,
    };
    guildSettings.set(guild, settings);
  }
  return settings;
};

export const wireGuildSettings = (guild: string) => {
  const settings = settingsOf(guild);
  return {
    guild_id: guild === "@me" ? null : guild,
    muted: settings.muted,
    mute_config: settings.mute_config,
    message_notifications: settings.message_notifications,
    suppress_everyone: settings.suppress_everyone,
    suppress_roles: settings.suppress_roles,
    hide_muted_channels: settings.hide_muted_channels,
    mobile_push: true,
    mute_scheduled_events: false,
    notify_highlights: 0,
    flags: settings.flags,
    version: 1,
    channel_overrides: [...settings.overrides].map(([channel_id, override]) => ({ channel_id, ...override })),
  };
};

// Alice's settings as Discord keeps them: a protobuf message in base64, of
// which the fake knows the status, field 11, holding the custom status, and
// reads the join sounds.
export const protoBytes = (field: number, bytes: Uint8Array) => {
  const out = [field << 3 | 2];
  for (let length = bytes.length; ; length >>= 7) {
    if (length < 0x80) { out.push(length); break; }
    out.push(length & 0x7f | 0x80);
  }
  return new Uint8Array([...out, ...bytes]);
};

export const text = (value: string) => new TextEncoder().encode(value);

export const protoFixed64 = (field: number, value: bigint) => {
  const out = new Uint8Array(9);
  out[0] = field << 3 | 1;
  new DataView(out.buffer).setBigUint64(1, value, true);
  return out;
};

/** A protobuf message's fields, each its number and, for a length or a
 *  fixed64, its bytes, else its varint. */
function protoFields(bytes: Uint8Array): [number, Uint8Array | bigint][] {
  const fields: [number, Uint8Array | bigint][] = [];
  let at = 0;
  const varint = () => {
    let value = 0n;
    for (let shift = 0n; ; shift += 7n) {
      const byte = bytes[at++]!;
      value |= BigInt(byte & 0x7f) << shift;
      if (byte < 0x80) return value;
    }
  };
  while (at < bytes.length) {
    const key = Number(varint());
    const size = [0, 8, Number.NaN, 0, 0, 4][key & 7];
    const length = (key & 7) === 2 ? Number(varint()) : size!;
    if (length === 0) fields.push([key >> 3, varint()]);
    else fields.push([key >> 3, bytes.slice(at, at += length)]);
  }
  return fields;
}

/** `patch`'s top-level fields in place of `current`'s of the same
 *  numbers, as Discord applies a settings PATCH; the rest stay. */
export function mergeSettings(current: string, patch: string): string {
  const spans = (bytes: Uint8Array) => {
    const out: [number, Uint8Array][] = [];
    let at = 0;
    const varint = () => {
      let value = 0;
      for (let shift = 0; ; shift += 7) {
        const byte = bytes[at++]!;
        value += (byte & 0x7f) * 2 ** shift;
        if (byte < 0x80) return value;
      }
    };
    while (at < bytes.length) {
      const start = at;
      const key = varint();
      const wire = key & 7;
      if (wire === 0) varint();
      else if (wire === 1) at += 8;
      else if (wire === 5) at += 4;
      else { const length = varint(); at += length; }
      out.push([Math.floor(key / 8), bytes.slice(start, at)]);
    }
    return out;
  };
  const patched = spans(Buffer.from(patch, "base64"));
  const replaced = new Set(patched.map(([number]) => number));
  const kept = spans(Buffer.from(current, "base64")).filter(([number]) => !replaced.has(number));
  return Buffer.concat([...kept, ...patched].map(([, raw]) => raw)).toString("base64");
}

const fixed64 = (bytes: Uint8Array) => new DataView(bytes.buffer, bytes.byteOffset).getBigUint64(0, true);

/** The sound Alice's settings have join `guild`'s calls, the one for every
 *  server if it has none: [sound, its server or 0n for Discord's own]. */
export function joinSound(guild: string | null): [string, bigint] | undefined {
  const found = new Map<string, [string, bigint]>();
  for (const [number, guilds] of protoFields(Buffer.from(settings, "base64"))) {
    if (number !== 3 || typeof guilds === "bigint") continue;
    for (const [, entry] of protoFields(guilds).filter(([n]) => n === 1)) {
      const parts = protoFields(entry as Uint8Array);
      const key = parts.find(([n]) => n === 1)?.[1];
      const value = parts.find(([n]) => n === 2)?.[1];
      if (typeof key === "bigint" || !key || !value || typeof value === "bigint") continue;
      const sound = protoFields(value).find(([n]) => n === 6)?.[1];
      if (!sound || typeof sound === "bigint") continue;
      const ids = protoFields(sound);
      const id = ids.find(([n]) => n === 1)?.[1];
      const from = ids.find(([n]) => n === 2)?.[1];
      if (id instanceof Uint8Array) {
        found.set(String(fixed64(key)), [String(fixed64(id)), from instanceof Uint8Array ? fixed64(from) : 0n]);
      }
    }
  }
  return (guild ? found.get(guild) : undefined) ?? found.get("0");
}

// How many times GET /users/@me/settings-proto/1 was asked.
export let settingsReads = 0;
export function setSettingsReads<T extends typeof settingsReads>(value: T): T {
  settingsReads = value;
  return value;
}

export const settingsWrites: string[] = [];

export let rejectSettings = false;
export function setRejectSettings<T extends typeof rejectSettings>(value: T): T {
  rejectSettings = value;
  return value;
}

export let settings = Buffer.from(
  protoBytes(11, protoBytes(2, new Uint8Array([...protoBytes(1, text("Testing Icebreak")), ...protoBytes(3, text("🧪"))]))),
).toString("base64");
export function setSettings<T extends typeof settings>(value: T): T {
  settings = value;
  return value;
}

// The presence Alice's session last sent, if any.
export let alicePresence: unknown = null;
export function setAlicePresence<T extends typeof alicePresence>(value: T): T {
  alicePresence = value;
  return value;
}
