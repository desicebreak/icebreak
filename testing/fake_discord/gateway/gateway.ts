// Gateway sockets: sending to them and dispatching events.
import type { ServerWebSocket } from "bun";
import { GENERAL } from "../base/config.ts";
import { users } from "../base/users.ts";
import { syncVoiceStarted } from "../voice/voice_state.ts";

// --- Gateway ----------------------------------------------------------------

export type SocketData = {
  sequence: number;
  identified: boolean;
  /** Whether the session logged in as Bea, with the second token. */
  bea?: boolean;
  session: string;
  origin: string;
  voice?: boolean;
  /** The token a voice connection identified with. */
  voiceToken?: string;
  /** A stream connection: its key, from the token it identified with. */
  stream?: string;
  ssrc?: number;
  /** A viewer's stream, which starts once it asks for video with op 15. */
  waiting?: { key: Buffer; ssrc: number };
  /** A voice connection the server went silent on: it answers nothing,
   *  heartbeats included, while its media goes on. */
  silent?: boolean;
  /** A stream connection the server dropped, whose media goes on for its
   *  resume. */
  dropped?: boolean;
  /** A call connection's transport key, once it selected the protocol. */
  callKey?: Buffer;
  /** The cameras on in this call, by who films, as op 12 announced them. */
  cameras?: Set<string>;
  /** The member list this session subscribed to last in each server, by its id. */
  listings?: Map<string, string>;
  /** The ranges of rows of that list it asked for, in each server. */
  ranges?: Map<string, [number, number][]>;
  /** The servers this session subscribed to. A large one's messages reach
   *  only subscribers on Discord; here they're sent anyway. */
  subscribed?: Set<string>;
  /** Its server's active threads were synced, as a subscription with
   *  `threads` does once. */
  threadsSynced?: boolean;
  /** The gateway's zlib-stream compression was asked for; its header went
   *  once `zlibStarted`. */
  zlib?: boolean;
  zlibStarted?: boolean;
  /** A remote login: the client's key, the nonce it must prove, and the code. */
  remoteAuth?: { key?: CryptoKey; nonce?: Uint8Array; fingerprint?: string; scanned?: boolean; timer?: Timer };
};

export type Socket = ServerWebSocket<SocketData>;

export const sockets = new Set<Socket>();

export let sessions = 0;
export function setSessions<T extends typeof sessions>(value: T): T {
  sessions = value;
  return value;
}

/** Sessions whose connection dropped, with the events they missed, until
 *  they resume. A close with 1000 or 1001 ends the session instead. */
export const parked = new Map<string, { sequence: number; missed: { name: string; data: unknown }[] }>();

/** How long history and media take to answer, set by POST /_control/slow. */
export let slowMs = 0;
export function setSlowMs<T extends typeof slowMs>(value: T): T {
  slowMs = value;
  return value;
}

/** #general's topic, which POST /_control/topic changes; an empty body
 *  takes it away. */
export let generalTopic: string | null =
  `Co-op nights, plans and links. Ask <@${users.bob.id}> to join, keep <#${GENERAL}> on topic, and read the **house rules** at https://example.com/rules first.`;
export function setGeneralTopic<T extends typeof generalTopic>(value: T): T {
  generalTopic = value;
  return value;
}

/** How often clients asked for a member list, for GET /_control/list-requests. */
export let listRequests = 0;
export function setListRequests<T extends typeof listRequests>(value: T): T {
  listRequests = value;
  return value;
}

/** How often clients identified and resumed, for GET /_control/sessions. */
export const sessionCounts = { identifies: 0, resumes: 0 };

export function send(ws: Socket, op: number, d: unknown, t: string | null = null) {
  const s = op === 0 ? ++ws.data.sequence : null;
  sendGateway(ws, JSON.stringify({ op, d, s, t }));
}

/** Sends a gateway payload, in the connection's zlib stream when it asked for
 *  one. The fake stores rather than compresses, which is still a valid zlib
 *  stream: a stored block for each 64 KiB, then the empty stored block that
 *  is a sync flush. A payload over 64 KiB goes in two messages, as
 *  Discord's large ones may. */
export function sendGateway(ws: Socket, payload: string) {
  if (!ws.data.zlib) {
    ws.send(payload);
    return;
  }
  const data = Buffer.from(payload);
  const parts: Buffer[] = [];
  if (!ws.data.zlibStarted) {
    ws.data.zlibStarted = true;
    parts.push(Buffer.from([0x78, 0x01]));
  }
  for (let at = 0; at < data.length; at += 0xffff) {
    const block = data.subarray(at, at + 0xffff);
    const header = Buffer.alloc(5);
    header.writeUInt16LE(block.length, 1);
    header.writeUInt16LE(~block.length & 0xffff, 3);
    parts.push(header, block);
  }
  parts.push(Buffer.from([0x00, 0x00, 0x00, 0xff, 0xff]));
  const message = Buffer.concat(parts);
  if (message.length <= 0x10000) {
    ws.send(message);
    return;
  }
  ws.send(message.subarray(0, 0x10000));
  ws.send(message.subarray(0x10000));
}

export function dispatch(name: string, data: unknown) {
  for (const ws of sockets) if (ws.data.identified) send(ws, 0, data, name);
  for (const session of parked.values()) session.missed.push({ name, data });
  // Each move in voice may start or end a channel's session.
  if (name === "VOICE_STATE_UPDATE") syncVoiceStarted();
}
