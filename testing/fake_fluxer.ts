// A controllable Fluxer instance, for tests that must not touch a real one.
//
// Two independent origins run at once, on any host and port, each with its own
// discovery document, its own accounts, its own Gateway and its own rate limits,
// so a test can prove that one account's failure, 429 or sign-out leaves the
// other exactly where it was.
//
// Run it with bun, as testing/fake_discord.ts runs:
//   bun testing/fake_fluxer.ts --port 8080
// It answers `GET /_control/health` once it is listening, and everything under
// `/_control/` is a test's to shape the instance with:
//   POST /_control/discovery   what the next discovery document says
//   POST /_control/users       an account to sign in as
//   POST /_control/rate-limit  make a bucket, or the whole instance, 429
//   POST /_control/gateway     dispatch an event to every identified connection
//   GET  /_control/frames      the ops clients sent over the Gateway
//   POST /_control/close       close every connection with a code
//   GET  /_control/requests    every request this instance has seen
//   POST /_control/down        "true" to answer everything else 503, as an
//                              instance out of reach, and "false" to stop
// Direct messages and pictures: see fake_fluxer/messages.ts.
//
// The Gateway is a WebSocket speaking Fluxer's framing: a JSON envelope with
// `op`, `d`, `s` and `t`, compressed for the connection's lifetime when the
// client asked for `compress=zstd-stream`. A frame is written in pieces when a
// test asked for fragmentation, so a client's decoder is exercised.

import type { ServerWebSocket } from "bun";
import zlib from "node:zlib";

import { type Connection, type InstanceState, type Message, type Method,
  control, dispatch, instanceOf, instances, json, nextSequence, rateLimited,
  record, write } from "./fake_fluxer/state";
import { author, channelMessages, media, messageControl, snowflake } from "./fake_fluxer/messages";

/** The guilds an account is in. */
function guildsOf(state: InstanceState, account: string) {
  return [
    { id: "1", name: `guild of ${account}` },
    { id: "2", name: `second guild of ${account}` },
    ...(state.joined.get(account) ?? []).map((id) => ({ id, name: "Open guild" })),
  ];
}

/** The routes the API answers, by template. */
async function api(request: Request, url: URL, state: InstanceState): Promise<Response> {
  const body = request.method === "GET" ? "" : await request.text();
  const recorded = record(state, request, body);
  const limited = rateLimited(state, url.pathname);
  if (limited) return limited;

  // `@me` and an emoji's own name arrive percent-encoded; a route does not
  // care which way it was spelled.
  const path = decodeURIComponent(url.pathname).replace(/^\/api\/v1/, "");
  const method = request.method as Method;
  const token = recorded.headers["authorization"] ?? "";
  const account = state.sessions.get(token);

  if (path === "/auth/login" && method === "POST") {
    const parsed = JSON.parse(body) as { login: string; password: string };
    const user = state.users.get(parsed.login);
    if (!user || user.password !== parsed.password) {
      return json({ code: "INVALID_CREDENTIALS", message: "the name or password is wrong" }, 401);
    }
    // As Fluxer does: an account with a second factor answers with a ticket,
    // which the code is sent with.
    if (state.mfa.has(user.token)) {
      const ticket = `ticket-${user.token}`;
      state.tickets.set(ticket, user.token);
      return json({ mfa: true, ticket, totp: true, sms: false, webauthn: false });
    }
    state.sessions.set(user.token, user.id);
    return json({ token: user.token, user_id: user.id });
  }
  if (path === "/auth/login/mfa/totp" && method === "POST") {
    const parsed = JSON.parse(body) as { code: string; ticket: string };
    const owner = state.tickets.get(parsed.ticket);
    if (!owner || state.mfa.get(owner) !== parsed.code) {
      return json({ code: "INVALID_FORM_BODY", message: "invalid code" }, 400);
    }
    state.tickets.delete(parsed.ticket);
    const user = [...state.users.values()].find((u) => u.token === owner)!;
    state.sessions.set(user.token, user.id);
    return json({ token: user.token, user_id: user.id });
  }
  if (path === "/auth/logout") {
    state.sessions.delete(token);
    return new Response(null, { status: 204 });
  }
  if (!account) return json({ code: "UNAUTHORIZED", message: "no session" }, 401);
  if (path === "/users/@me") {
    return json(author(account));
  }
  if (path === "/users/@me/guilds") {
    return json(guildsOf(state, account));
  }
  if (path === "/users/@me/channels") {
    return json(
      (state.dms.get(account) ?? []).map((dm) => ({
        id: dm.channel,
        type: 1,
        recipients: [author(dm.user)],
      })),
    );
  }
  let match = path.match(/^\/guilds\/(\d+)\/channels$/);
  if (match) {
    const guild = match[1];
    return json([
      { id: `${guild}0`, type: 0, guild_id: guild, name: "general" },
      { id: `${guild}1`, type: 0, guild_id: guild, name: "random" },
    ]);
  }
  match = path.match(/^\/guilds\/(\d+)\/members$/);
  if (match) {
    return json([{ user: author(account), roles: [] }, { user: author("99"), roles: [] }]);
  }
  match = path.match(/^\/channels\/(\d+)\/messages\/pins$/);
  if (match) {
    const [first] = channelMessages(state, match[1], account);
    return json({ items: [{ message: first, pinned_at: first.timestamp }], has_more: false });
  }
  match = path.match(/^\/channels\/(\d+)\/messages\/(\d+)\/reactions\/([^/]+)\/@me$/);
  if (match && (method === "PUT" || method === "DELETE")) {
    const message = channelMessages(state, match[1], account).find((kept) => kept.id === match![2]);
    if (!message) return json({ code: "UNKNOWN_MESSAGE", message: "no such message" }, 404);
    const name = decodeURIComponent(match[3]);
    let reaction = message.reactions.find((kept) => kept.emoji.name === name);
    if (method === "PUT" && !reaction?.me) {
      if (!reaction) {
        reaction = { emoji: { id: null, name }, count: 0, me: false };
        message.reactions.push(reaction);
      }
      reaction.count += 1;
      reaction.me = true;
    } else if (method === "DELETE" && reaction?.me) {
      reaction.count -= 1;
      reaction.me = false;
      message.reactions = message.reactions.filter((kept) => kept.count > 0);
    }
    // The session that reacted is not told: it changed its own row.
    return new Response(null, { status: 204 });
  }
  match = path.match(/^\/channels\/(\d+)\/messages\/(\d+)\/reactions\/([^/]+)\/users$/);
  if (match && method === "GET") {
    const message = channelMessages(state, match[1], account).find((kept) => kept.id === match![2]);
    if (!message) return json({ code: "UNKNOWN_MESSAGE", message: "no such message" }, 404);
    const name = decodeURIComponent(match[3]);
    const reaction = message.reactions.find((kept) => kept.emoji.name === name);
    return json(reaction?.me ? [author(account)] : []);
  }
  match = path.match(/^\/channels\/(\d+)\/messages\/(\d+)\/ack$/);
  if (match && method === "POST") {
    return new Response(null, { status: 204 });
  }
  match = path.match(/^\/channels\/(\d+)\/messages\/(\d+)$/);
  if (match && (method === "PATCH" || method === "DELETE")) {
    const kept = channelMessages(state, match[1], account);
    const at = kept.findIndex((message) => message.id === match![2]);
    if (at < 0) return json({ code: "UNKNOWN_MESSAGE", message: "no such message" }, 404);
    if (method === "DELETE") {
      kept.splice(at, 1);
      dispatch(state, "MESSAGE_DELETE", { id: match[2], channel_id: match[1] });
      return new Response(null, { status: 204 });
    }
    if (kept[at].author.id !== account) {
      return json({ code: "CANNOT_EDIT_OTHER_USER_MESSAGE", message: "not yours" }, 403);
    }
    kept[at] = { ...kept[at], content: JSON.parse(body).content, edited_timestamp: new Date().toISOString() };
    dispatch(state, "MESSAGE_UPDATE", kept[at]);
    return json(kept[at]);
  }
  if (/^\/channels\/\d+\/typing$/.test(path) && method === "POST") {
    return new Response(null, { status: 204 });
  }
  match = path.match(/^\/channels\/(\d+)\/messages$/);
  if (match && method === "GET") {
    // Newest first, as Fluxer pages a channel: at most `limit`, before a
    // message when one is named.
    const limit = Math.min(Number(url.searchParams.get("limit") ?? 50), 100);
    const before = url.searchParams.get("before");
    const older = channelMessages(state, match[1], account).filter(
      (kept) => !before || BigInt(kept.id) < BigInt(before),
    );
    return json(older.reverse().slice(0, limit));
  }
  if (match && method === "POST") {
    const message: Message = {
      id: snowflake(state),
      channel_id: match[1],
      author: author(account),
      content: JSON.parse(body).content,
      timestamp: new Date().toISOString(),
      edited_timestamp: null,
      attachments: [],
      reactions: [],
    };
    channelMessages(state, match[1], account).push(message);
    dispatch(state, "MESSAGE_CREATE", message);
    return json(message);
  }
  if (path === "/search/messages" && method === "POST") {
    // As Fluxer reads a search: a scope, its context, the words, and a page
    // counted from one.
    const parsed = JSON.parse(body) as {
      context_guild_id?: string;
      context_channel_id?: string;
      content?: string;
      page?: number;
      hits_per_page?: number;
    };
    const place = parsed.context_guild_id ?? parsed.context_channel_id;
    if (!place) {
      return json({ code: "INVALID_FORM_BODY", message: "a context is required" }, 400);
    }
    const page = parsed.page ?? 1;
    const channel = parsed.context_guild_id ? `${parsed.context_guild_id}0` : place;
    const messages = Array.from({ length: 3 }, (_, at) => ({
      ...channelMessages(state, channel, account)[0],
      id: `${(page - 1) * 3 + at + 1}`,
      content: `match for ${parsed.content ?? ""} in ${place}`,
    }));
    return json({ messages, channels: [], total: 3, hits_per_page: parsed.hits_per_page ?? 25, page });
  }
  if (path === "/discovery/guilds" && method === "GET") {
    const limit = Number(url.searchParams.get("limit") ?? 24);
    if (limit > 48) return json({ code: "INVALID_FORM_BODY", message: "limit is at most 48" }, 400);
    const query = url.searchParams.get("query") ?? "";
    const guilds = [
      {
        id: "50",
        name: "Open guild",
        icon: null,
        description: "Anybody may join.",
        member_count: 12,
        online_count: 3,
      },
    ].filter((guild) => guild.name.toLowerCase().includes(query.toLowerCase()));
    return json({ guilds, total: guilds.length, category_counts: [] });
  }
  match = path.match(/^\/discovery\/guilds\/(\d+)\/join$/);
  if (match && method === "POST") {
    const joined = state.joined.get(account) ?? [];
    if (!joined.includes(match[1])) joined.push(match[1]);
    state.joined.set(account, joined);
    return new Response(null, { status: 204 });
  }
  if (path === "/gateway") {
    return json({ url: `${url.origin.replace(/^http/, "ws")}/gateway` });
  }
  return json({ code: "UNKNOWN_ROUTE", message: `${method} ${url.pathname}` }, 404);
}


const port = Number(process.argv[process.argv.indexOf("--port") + 1] ?? 0);
let down = false;
const server = Bun.serve<Connection>({
  port: port || undefined,
  fetch(request, serverRef) {
    const url = new URL(request.url);
    if (url.pathname === "/_control/down") {
      return request.text().then((body) => {
        down = body === "true";
        return json({});
      });
    }
    if (down && !url.pathname.startsWith("/_control/")) return json({ code: "DOWN" }, 503);
    if (url.pathname.startsWith("/_control/")) {
      const { state } = instanceOf(request);
      return messageControl(request, url, state).then((handled) => handled ?? control(request, url));
    }
    if (url.pathname.startsWith("/media/")) {
      const { state } = instanceOf(request);
      record(state, request, "");
      return media(state, url);
    }
    if (url.pathname === "/.well-known/fluxer") {
      const { state } = instanceOf(request);
      record(state, request, "");
      return json(state.discovery);
    }
    if (url.pathname === "/gateway") {
      const name = url.port || "0";
      const zstd = url.searchParams.get("compress") === "zstd-stream";
      const upgraded = serverRef.upgrade(request, { data: { instance: name, zstd } });
      if (upgraded) return undefined as unknown as Response;
      return json({ code: "NOT_A_WEBSOCKET" }, 426);
    }
    if (url.pathname.startsWith("/api/")) {
      const { state } = instanceOf(request);
      return api(request, url, state);
    }
    const { state } = instanceOf(request);
    record(state, request, "");
    return json({ code: "NOT_FOUND", message: url.pathname }, 404);
  },
  websocket: {
    open(socket) {
      const state = instances.get(socket.data.instance);
      if (!state) return;
      state.sockets.add(socket);
      if (socket.data.zstd) {
        // One stream each way for the connection's life, as Fluxer's.
        const compress = zlib.createZstdCompress();
        compress.on("data", (chunk: Buffer) => socket.send(chunk));
        const decompress = zlib.createZstdDecompress();
        decompress.on("data", (chunk: Buffer) => frame(socket, chunk.toString()));
        socket.data.compress = compress;
        socket.data.decompress = decompress;
      }
      // Hello, with the interval the client heartbeats at.
      write(socket, JSON.stringify({ op: 10, d: { heartbeat_interval: 41_250 } }), state);
    },
    message(socket, message) {
      const bytes = typeof message === "string" ? Buffer.from(message) : Buffer.from(message);
      if (socket.data.decompress) {
        socket.data.decompress.write(bytes);
        return;
      }
      frame(socket, bytes.toString());
    },
    close(socket) {
      instances.get(socket.data.instance)?.sockets.delete(socket);
      socket.data.compress?.end();
      socket.data.decompress?.end();
    },
  },
});

/** What one client frame does. */
function frame(socket: ServerWebSocket<Connection>, text: string): void {
  const state = instances.get(socket.data.instance);
  if (!state) return;
  const frame = JSON.parse(text) as {
    op: number;
    d?: { token?: string; session_id?: string; seq?: number };
  };
  state.frames.push(frame.op);
  if (frame.op === 1) {
    // A heartbeat is acknowledged at once, as the instance must.
    write(socket, JSON.stringify({ op: 11 }), state);
    return;
  }
  if (frame.op === 2) {
    const token = frame.d?.token ?? "";
    const account = state.sessions.get(token);
    if (!account) {
      // Fluxer closes a connection whose token it refuses.
      socket.close(4004, "Authentication failed");
      return;
    }
    socket.data.account = account;
    write(
      socket,
      JSON.stringify({
        op: 0,
        t: "READY",
        s: nextSequence(state),
        d: {
          session_id: `session-${account}`,
          user: author(account),
          guilds: guildsOf(state, account).map((guild) => ({
            ...guild,
            channels: [{ id: `${guild.id}0`, type: 0, guild_id: guild.id, name: "general" }],
          })),
          private_channels: [],
        },
      }),
      state,
    );
    return;
  }
  if (frame.op === 6) {
    // A resume replays what the session has not acknowledged, then says so.
    const session = frame.d?.session_id ?? "";
    const account = [...state.sessions.entries()].find(([token]) => token === frame.d?.token)?.[1];
    if (!account) {
      socket.close(4004, "Authentication failed");
      return;
    }
    socket.data.account = account;
    for (const buffered of state.replay.get(session) ?? []) {
      write(socket, buffered, state);
    }
    write(
      socket,
      JSON.stringify({ op: 0, t: "RESUMED", s: nextSequence(state), d: { session_id: session } }),
      state,
    );
  }
}

console.error(`fake Fluxer listening on ${server.url}`);
