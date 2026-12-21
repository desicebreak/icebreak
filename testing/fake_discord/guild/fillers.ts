// The large, quiet filler servers' ids and Alice's folders.
import { protoBytes, text } from "../base/settings.ts";

// --- Filler servers -------------------------------------------------------

// What a large account's other servers hold, each: channels, in categories of
// ten, roles and custom emoji.
export const FILLER_CHANNELS = 50;

export const FILLER_ROLES = 50;

export const FILLER_EMOJI = 50;

const FILLER_START = 1_500_000_000_000_000_000n;

/** The filler servers' text channels, with the server each is in. */
export const fillerChannels = new Map<string, string>();

export function fillerId(server: number, item: number): string {
  return (FILLER_START + BigInt(server) * 1000n + BigInt(item)).toString();
}

// The server list in Alice's settings, GuildFolders (field 14): a list of
// entries, each a folder of servers or one server on its own. A folder has
// an id, an Int64Value, and may have a name and a colour, wrappers too.
export function folderEntry(servers: string[], id?: number, name?: string, color?: number) {
  const varint = (field: number, value: bigint) => {
    const out = [field << 3];
    for (; value >= 0x80n; value >>= 7n) out.push(Number(value & 0x7fn) | 0x80);
    return new Uint8Array([...out, Number(value)]);
  };
  const packed = new Uint8Array(servers.length * 8);
  servers.forEach((server, index) => new DataView(packed.buffer).setBigUint64(index * 8, BigInt(server), true));
  return protoBytes(1, new Uint8Array([
    ...protoBytes(1, packed),
    ...(id === undefined ? [] : protoBytes(2, varint(1, BigInt(id)))),
    ...(name === undefined ? [] : protoBytes(3, protoBytes(1, text(name)))),
    ...(color === undefined ? [] : protoBytes(4, varint(1, BigInt(color)))),
  ]));
}
