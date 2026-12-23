import type { ServerWebSocket } from "bun";
import zlib from "node:zlib";

export type Method = "GET" | "POST" | "PUT" | "PATCH" | "DELETE";

/** One Gateway connection: its instance, the account it identified as, and
 * for a `zstd-stream` connection, its two halves of the stream. */
export interface Connection {
  instance: string;
  zstd: boolean;
  account?: string;
  compress?: zlib.ZstdCompress;
  decompress?: zlib.ZstdDecompress;
}

/** A message as Fluxer sends it: ISO 8601 times, its author whole. */
export interface Message {
  id: string;
  channel_id: string;
  author: { id: string; username: string; global_name: string | null };
  content: string;
  timestamp: string;
  edited_timestamp: string | null;
  attachments: unknown[];
  reactions: { emoji: { id: string | null; name: string }; count: number; me: boolean }[];
}

interface RecordedRequest {
  method: string;
  path: string;
  query: string;
  headers: Record<string, string>;
  body: string;
  account: string | null;
}

interface Bucket {
  route: string;
  remaining: number;
  reset_in_ms: number;
  global: boolean;
}

export interface InstanceState {
  /** What the discovery document says. */
  discovery: Record<string, unknown>;
  /** Accounts that may sign in, by their typed identity. */
  users: Map<string, { id: string; username: string; password: string; token: string }>;
  /** Tokens that are signed in. */
  sessions: Map<string, string>;
  /** Buckets over their limit. */
  buckets: Bucket[];
  /** Every request, in order. */
  requests: RecordedRequest[];
  /** Gateway connections, with the session each identified as. */
  sockets: Set<ServerWebSocket<Connection>>;
  /** Frames of the replay buffer, by session. */
  replay: Map<string, string[]>;
  /** Whether frames are written in pieces. */
  fragment: boolean;
  /** MFA codes this instance accepts. */
  mfa: Map<string, string>;
  /** MFA tickets a password answered with, and whose token each is. */
  tickets: Map<string, string>;
  /** Each channel's messages, oldest first. */
  messages: Map<string, Message[]>;
  /** Guilds an account joined from discovery, by account. */
  joined: Map<string, string[]>;
  /** Each account's direct messages, by account. */
  dms: Map<string, { channel: string; user: string }[]>;
  /** The files the media route serves, by attachment id. */
  files: Map<string, Uint8Array<ArrayBuffer>>;
  /** The last snowflake handed out. */
  snowflake: number;
  /** The ops clients sent over the Gateway, in order. */
  frames: number[];
  /** The last dispatch's sequence. */
  sequence?: number;
}

export const instances = new Map<string, InstanceState>();

function emptyState(origin: string, name: string): InstanceState {
  return {
    discovery: {
      version: 1,
      endpoints: {
        api_public: `${origin}/api`,
        api_client: `${origin}/app-api`,
        api_transport: `${origin}/desktop-api`,
        gateway: `ws://${origin.replace(/^https?:\/\//, "")}/gateway?instance=${name}`,
        media: `${origin}/media`,
        upload_relay: `${origin}/relay`,
        static_cdn: `${origin}/static`,
        marketing: origin,
        admin: `${origin}/admin`,
        invite: `${origin}/invite`,
      },
      features: {
        registration: "invite",
        account_identity: "username_or_email",
        sso: false,
        captcha: "altcha",
        age: "declared",
        voice: true,
        gifs: true,
        stickers: true,
        premium: false,
        experiments: false,
        admin: true,
        notices: [],
      },
      limits: {
        message_length: 4000,
        attachment_count: 10,
        attachment_bytes: 8 * 1024 * 1024,
        upload_bytes: 25 * 1024 * 1024,
        username_length: 32,
        nickname_length: 32,
        guild_count: 100,
        rate_limit_retry_cap_ms: 60_000,
      },
    },
    users: new Map(),
    sessions: new Map(),
    buckets: [],
    requests: [],
    sockets: new Set(),
    replay: new Map(),
    fragment: false,
    mfa: new Map(),
    tickets: new Map(),
    messages: new Map(),
    joined: new Map(),
    dms: new Map(),
    files: new Map(),
    snowflake: 1000,
    frames: [],
  };
}

function stateFor(name: string, origin: string): InstanceState {
  let state = instances.get(name);
  if (!state) {
    state = emptyState(origin, name);
    instances.set(name, state);
  }
  return state;
}

/** The instance a request is for, from the port it came in on. */
export function instanceOf(request: Request): { name: string; state: InstanceState } {
  const url = new URL(request.url);
  const name = url.port || "0";
  return { name, state: stateFor(name, `${url.protocol}//${url.host}`) };
}

export function json(value: unknown, status = 200, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(value), {
    status,
    headers: { "content-type": "application/json", ...headers },
  });
}

export function record(state: InstanceState, request: Request, body: string): RecordedRequest {
  const url = new URL(request.url);
  const headers: Record<string, string> = {};
  request.headers.forEach((value, name) => {
    headers[name.toLowerCase()] = value;
  });
  const recorded: RecordedRequest = {
    method: request.method,
    path: url.pathname,
    query: url.search,
    headers,
    body,
    account: state.sessions.get(headers["authorization"] ?? "") ?? null,
  };
  state.requests.push(recorded);
  return recorded;
}

/** The bucket a request counts against, as Fluxer keys them. */
function bucketFor(state: InstanceState, path: string): Bucket | undefined {
  const route = decodeURIComponent(path);
  return state.buckets.find((bucket) => {
    if (bucket.global) return true;
    return route.includes(bucket.route);
  });
}

export function rateLimited(state: InstanceState, path: string): Response | null {
  const bucket = bucketFor(state, path);
  if (!bucket) return null;
  if (bucket.remaining > 0) {
    bucket.remaining -= 1;
    return null;
  }
  return json(
    { code: "RATE_LIMITED", message: "slow down", retry_after: bucket.reset_in_ms / 1000 },
    429,
    {
      "retry-after": String(Math.ceil(bucket.reset_in_ms / 1000)),
      "x-ratelimit-global": bucket.global ? "true" : "false",
      "x-ratelimit-remaining": "0",
      "x-ratelimit-reset-after": String(bucket.reset_in_ms / 1000),
    },
  );
}

export async function control(request: Request, url: URL): Promise<Response> {
  const { state } = instanceOf(request);
  switch (url.pathname) {
    case "/_control/health":
      return json({ ok: true });
    case "/_control/discovery": {
      const body = await request.json();
      state.discovery = { ...state.discovery, ...body };
      return json({ ok: true });
    }
    case "/_control/users": {
      const body = (await request.json()) as { id: string; username: string; password: string; token: string };
      state.users.set(body.username, body);
      state.users.set(body.id, body);
      // Its token is a session already, as one signed in before the fake
      // restarted.
      state.sessions.set(body.token, body.id);
      return json({ ok: true, token: body.token });
    }
    case "/_control/mfa": {
      const body = (await request.json()) as { token: string; code: string };
      state.mfa.set(body.token, body.code);
      return json({ ok: true });
    }
    case "/_control/rate-limit": {
      const body = (await request.json()) as Bucket;
      state.buckets.push({
        route: body.route ?? "",
        remaining: body.remaining ?? 0,
        reset_in_ms: body.reset_in_ms ?? 1000,
        global: body.global ?? false,
      });
      return json({ ok: true });
    }
    case "/_control/rate-limit/clear":
      state.buckets = [];
      return json({ ok: true });
    case "/_control/fragment": {
      const body = (await request.json()) as { fragment: boolean };
      state.fragment = body.fragment;
      return json({ ok: true });
    }
    case "/_control/requests":
      return json({ requests: state.requests, sessions: [...state.sessions.values()] });
    case "/_control/requests/clear":
      state.requests = [];
      return json({ ok: true });
    case "/_control/logout": {
      const body = (await request.json()) as { token: string };
      state.sessions.delete(body.token);
      return json({ ok: true });
    }
    case "/_control/gateway": {
      const body = (await request.json()) as { t: string; d: unknown; s?: number };
      const sent = dispatch(state, body.t, body.d, body.s);
      return json({ ok: true, sent });
    }
    case "/_control/frames":
      // The ops the clients sent, in order, so a test can see an identify.
      return json({ frames: state.frames });
    case "/_control/close": {
      // Closes every connection with a code, as an instance ending sessions.
      const body = (await request.json()) as { code: number };
      for (const socket of state.sockets) socket.close(body.code, "closed by the test");
      return json({ ok: true });
    }
    default:
      return json({ code: "UNKNOWN_CONTROL", message: url.pathname }, 404);
  }
}

/** Sends one dispatch to every connection that identified, as Fluxer sends
 * an account's events only to its own sessions. */
export function dispatch(state: InstanceState, name: string, payload: unknown, sequence?: number): number {
  const envelope = JSON.stringify({ op: 0, t: name, d: payload, s: sequence ?? nextSequence(state) });
  let sent = 0;
  for (const socket of state.sockets) {
    if (!socket.data.account) continue;
    write(socket, envelope, state);
    sent += 1;
  }
  return sent;
}

export function nextSequence(state: InstanceState): number {
  state.sequence = (state.sequence ?? 0) + 1;
  return state.sequence;
}

/** Writes a frame: through the connection's zstd stream when it asked for
 * one, else in pieces when the test asked for fragmentation. */
export function write(socket: ServerWebSocket<Connection>, frame: string, state: InstanceState): void {
  const { compress } = socket.data;
  if (compress) {
    compress.write(frame);
    compress.flush();
    return;
  }
  const encoded = new TextEncoder().encode(frame);
  if (!state.fragment || encoded.length < 8) {
    socket.send(encoded);
    return;
  }
  // A frame split into two pieces, which a decoder must join.
  const cut = Math.floor(encoded.length / 2);
  socket.send(encoded.subarray(0, cut));
  socket.send(encoded.subarray(cut));
}
