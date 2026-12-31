// What the client sends on the gateway.
import {
  ALICE,
  apiToken,
  CREATE_ROOM,
  GUILD,
  refreshingTo,
  SECOND_TOKEN,
  setApiToken,
  setRefreshingTo,
  world,
} from "../base/config.ts";
import { userById, users } from "../base/users.ts";
import { alicePresence, setAlicePresence } from "../base/settings.ts";
import { member } from "../chat/members.ts";
import { messages } from "../chat/messages.ts";
import { threads, visibleThread, wireThread, wireThreadMember } from "../chat/threads.ts";
import {
  channelInfoRequests,
  streamKey,
  streamOf,
  streams,
  voice,
  voiceStarted,
  wireStream,
} from "../voice/voice_state.ts";
import {
  dispatch,
  listRequests,
  parked,
  send,
  sessionCounts,
  setListRequests,
  sockets,
  type Socket,
} from "./gateway.ts";
import { setVoiceToken, VOICE_TOKEN, voiceEndpoint, voiceToken } from "../voice/voice_types.ts";
import { serverSounds } from "../voice/soundboard.ts";
import { announce, makeRoom, moved } from "../voice/rooms.ts";
import { calls, callToken, wireCall } from "../voice/calls.ts";
import { envMemberList, envMembersChunk } from "../app/env.ts";
import { wireMessage } from "../chat/wire_message.ts";
import { guild } from "../guild/guild_wire.ts";
import { ready, readySupplemental } from "../guild/ready.ts";
import { listId, memberList } from "../guild/member_list.ts";

export function gatewayMessage(ws: Socket, text: string) {
  let payload: { op?: number; d?: any };
  try {
    payload = JSON.parse(text);
  } catch {
    console.error("gateway: not JSON:", text.slice(0, 200));
    return;
  }
  const d = payload.d ?? {};
  switch (payload.op) {
    case 1: // Heartbeat
      send(ws, 11, null);
      break;
    case 2: // Identify
      if (d.token !== apiToken && d.token !== SECOND_TOKEN) {
        console.error("gateway: identify with an unexpected token; closing");
        ws.close(4004, "Authentication failed.");
        return;
      }
      ws.data.bea = d.token === SECOND_TOKEN;
      ws.data.identified = true;
      sessionCounts.identifies++;
      if (refreshingTo && !ws.data.bea) {
        setApiToken(refreshingTo);
        setRefreshingTo(null);
        send(ws, 0, { ...ready(ws, d.client_state), auth_token: apiToken }, "READY");
      } else {
        send(ws, 0, ready(ws, d.client_state), "READY");
      }
      send(ws, 0, readySupplemental(), "READY_SUPPLEMENTAL");
      // Calls going on, as Icebreak's capabilities ask.
      for (const channel of calls.keys()) send(ws, 0, wireCall(channel), "CALL_CREATE");
      break;
    case 6: {
      // Resume: replay what the session missed, then RESUMED.
      // The new WebSocket can send RESUME before Bun dispatches the old
      // connection's close callback. Sessions outlive their transport, so
      // allow the handoff directly from that connection as well as parked.
      const previous = [...sockets].find(other => other !== ws && other.data.identified && other.data.session === d.session_id);
      const session = parked.get(d.session_id) ?? (previous ? { sequence: previous.data.sequence, missed: [] } : undefined);
      const tokenOk = d.token === apiToken || d.token === SECOND_TOKEN;
      if (!tokenOk || !session || d.seq !== session.sequence) {
        console.error(`gateway: can't resume ${d.session_id} at ${d.seq} (parked sequence ${session?.sequence}, token matches: ${tokenOk})`);
        send(ws, 9, false);
        return;
      }
      parked.delete(d.session_id);
      if (previous) {
        previous.data.identified = false;
        previous.close(4000, "Session resumed on another connection");
      }
      ws.data.session = d.session_id;
      ws.data.sequence = session.sequence;
      ws.data.bea = d.token === SECOND_TOKEN;
      ws.data.identified = true;
      sessionCounts.resumes++;
      console.log(`gateway: resumed ${d.session_id}, replaying ${session.missed.length} events`);
      for (const event of session.missed) send(ws, 0, event.data, event.name);
      send(ws, 0, {}, "RESUMED");
      break;
    }
    case 3: // Presence
      setAlicePresence(d);
      console.log(`gateway: presence ${JSON.stringify(d)}`);
      break;
    case 4: {
      // Voice state: Alice shows in the channel or DM call, and gets its voice server.
      const channel: string | null = d.channel_id ?? null;
      const guild: string | null = d.guild_id ?? null;
      const before = voice.get(ALICE);
      if (before && before.channel !== channel) endStream(streamKey(before.guild, before.channel, ALICE), "user_requested");
      if (channel) {
        voice.set(ALICE, {
          guild,
          channel,
          self_mute: !!d.self_mute,
          self_deaf: !!d.self_deaf,
          session: ws.data.session,
          self_stream: before?.channel === channel && before.self_stream,
          self_video: !!d.self_video,
          suppress: before?.channel === channel && before.suppress,
        });
      } else {
        voice.delete(ALICE);
      }
      moved(ALICE, before, ws.data.origin);
      // Joining from another session, as after a client that never left,
      // moves the voice state to this one, which gets a voice server too.
      if (channel && (before?.channel !== channel || before.session !== ws.data.session)) {
        const server = guild
          ? { guild_id: guild, token: VOICE_TOKEN }
          : { guild_id: null, channel_id: channel, token: callToken(channel) };
        if (guild) setVoiceToken(VOICE_TOKEN);
        send(ws, 0, { ...server, endpoint: voiceEndpoint(ws) }, "VOICE_SERVER_UPDATE");
        if (channel === CREATE_ROOM) makeRoom(ws);
      }
      break;
    }
    case 18: {
      // Go Live: only into the voice channel or DM call Alice is in.
      const guild: string | null = d.guild_id ?? null;
      const key = streamKey(guild, d.channel_id, ALICE);
      const state = voice.get(ALICE);
      if (state?.guild !== guild || state?.channel !== d.channel_id || d.type !== (guild ? "guild" : "call")) {
        send(ws, 0, { stream_key: key, unavailable: false, reason: "unauthorized" }, "STREAM_DELETE");
        break;
      }
      // A new stream starts paused until its streamer unpauses it with op 22.
      const stream = { viewers: new Set<string>(), paused: true };
      streams.set(key, stream);
      state.self_stream = true;
      announce(ALICE);
      send(ws, 0, wireStream(key, stream), "STREAM_CREATE");
      send(ws, 0, streamServer(ws, key), "STREAM_SERVER_UPDATE");
      break;
    }
    case 19: // Stop streaming or watching
      if (d.stream_key?.endsWith(`:${ALICE}`)) {
        endStream(d.stream_key, "user_requested");
      } else {
        const stream = streams.get(d.stream_key);
        if (stream?.viewers.delete(ALICE)) send(ws, 0, { stream_key: d.stream_key, unavailable: false, reason: "user_requested" }, "STREAM_DELETE");
      }
      break;
    case 20: {
      // Watch: a running stream in the voice channel Alice is in.
      const key: string = d.stream_key ?? "";
      const stream = streams.get(key);
      const { channel } = streamOf(key);
      if (!stream || voice.get(ALICE)?.channel !== channel) {
        send(ws, 0, { stream_key: key, unavailable: true, reason: "unauthorized" }, "STREAM_DELETE");
        break;
      }
      stream.viewers.add(ALICE);
      send(ws, 0, wireStream(key, stream), "STREAM_CREATE");
      send(ws, 0, streamServer(ws, key), "STREAM_SERVER_UPDATE");
      break;
    }
    case 22: {
      const stream = streams.get(d.stream_key);
      if (stream) {
        stream.paused = !!d.paused;
        dispatch("STREAM_UPDATE", wireStream(d.stream_key, stream));
      }
      break;
    }
    case 6: // Resume: not kept, so start over as Discord does.
      send(ws, 9, false);
      break;
    case 8: {
      // Request guild members: a search by name, or these users.
      const asked = world?.byId.get(String([d.guild_id].flat()[0]));
      if (asked) {
        envMembersChunk(asked, d);
        break;
      }
      if (typeof d.query === "string") {
        const query = d.query.toLowerCase();
        const found = Object.values(users)
          .filter((user) => [user.username, user.global_name].some((name) => name.toLowerCase().startsWith(query)))
          .slice(0, d.limit || 100);
        dispatch("GUILD_MEMBERS_CHUNK", {
          guild_id: GUILD,
          members: found.map((user) => member(user)),
          chunk_index: 0,
          chunk_count: 1,
          ...(d.nonce ? { nonce: d.nonce } : {}),
        });
        break;
      }
      const ids: string[] = d.user_ids ?? [];
      const found = ids.map((id) => userById.get(id)).filter((user) => user !== undefined);
      dispatch("GUILD_MEMBERS_CHUNK", {
        guild_id: GUILD,
        members: found.map((user) => member(user)),
        chunk_index: 0,
        chunk_count: 1,
        not_found: ids.filter((id) => !userById.has(id)),
        ...(d.nonce ? { nonce: d.nonce } : {}),
      });
      break;
    }
    case 31:
      // Request soundboard sounds: one SOUNDBOARD_SOUNDS for each server.
      for (const id of d.guild_ids ?? []) {
        send(ws, 0, { guild_id: id, soundboard_sounds: id === GUILD ? serverSounds : [] }, "SOUNDBOARD_SOUNDS");
      }
      break;
    case 43: {
      // Request channel info: each of the server's voice channels, with when
      // its session started while someone is in it. Only the web client's own
      // request is answered, so a test notices one that differs from it.
      if (JSON.stringify(d.fields) !== JSON.stringify(["status", "voice_start_time"])) {
        console.warn(`op 43 asked for ${JSON.stringify(d.fields)}, not the web client's fields`);
        break;
      }
      channelInfoRequests.push(d.guild_id);
      const ids = new Set<string>(
        (d.guild_id === GUILD ? guild().channels : [])
          .filter((channel) => channel.type === 2 || channel.type === 13)
          .map((channel) => channel.id),
      );
      for (const [channel, started] of voiceStarted) if (started.guild === d.guild_id) ids.add(channel);
      const wanted = (d.fields ?? []).includes("voice_start_time");
      const statuses = (d.fields ?? []).includes("status");
      send(ws, 0, {
        guild_id: d.guild_id,
        channels: [...ids].map((id) => ({
          id,
          ...(statuses ? { status: null } : {}),
          ...(wanted ? { voice_start_time: voiceStarted.get(id)?.at ?? null } : {}),
        })),
      }, "CHANNEL_INFO");
      break;
    }
    case 37: {
      // Guild subscriptions: messages are sent anyway; a channel's member
      // list is sent when asked for, the ranges of rows asked for. The list
      // subscribed to before stops, and so do ranges no longer asked for,
      // which Discord says with INVALIDATE; new ranges come with SYNC.
      for (const [guildId, subscription] of Object.entries<any>(d.subscriptions ?? {})) {
        (ws.data.subscribed ??= new Set()).add(guildId);
        // Subscribing with `threads` syncs the server's active threads Alice
        // may see, with her thread members and each one's newest message.
        if (guildId === GUILD && subscription.threads && !ws.data.threadsSynced) {
          ws.data.threadsSynced = true;
          const active = [...threads.values()].filter((thread) => !thread.archived && visibleThread(thread));
          send(ws, 0, {
            guild_id: GUILD,
            threads: active.map((thread) => {
              const { member: _member, ...wire } = wireThread(thread) as Record<string, unknown>;
              return wire;
            }),
            members: active.filter((thread) => thread.members.has(ALICE)).map(wireThreadMember),
            most_recent_messages: active
              .map((thread) => messages.get(thread.id)!.at(-1))
              .filter((message) => message !== undefined)
              .map((message) => ({ ...wireMessage(message, ws.data.origin), guild_id: GUILD })),
          }, "THREAD_LIST_SYNC");
        }
        const channel = Object.keys(subscription.channels ?? {})[0];
        const envServer = world?.byId.get(guildId);
        if ((guildId !== GUILD && !envServer) || channel === undefined) continue;
        setListRequests(listRequests + 1);
        const id = listId(channel);
        const listing = (ws.data.listings ??= new Map()).get(guildId);
        const asked = (ws.data.ranges ??= new Map());
        const ranges: [number, number][] = subscription.channels[channel] ?? [[0, 99]];
        let before = asked.get(guildId) ?? [];
        if (listing !== undefined && listing !== id) {
          const ops = before.map((range) => ({ op: "INVALIDATE", range }));
          send(ws, 0, { guild_id: guildId, id: listing, ops }, "GUILD_MEMBER_LIST_UPDATE");
          before = [];
        }
        ws.data.listings.set(guildId, id);
        asked.set(guildId, ranges);
        const has = (list: [number, number][], [start, end]: [number, number]) =>
          list.some(([from, to]) => from === start && to === end);
        const list = envServer ? envMemberList(envServer, id) : memberList(id);
        const items = list.ops[0]!.items;
        const gone = before.filter((range) => !has(ranges, range));
        // The same ranges again sync them all once more.
        const added = ranges.filter((range) => !has(before, range));
        const synced = gone.length === 0 && added.length === 0 ? ranges : added;
        const ops = [
          ...gone.map((range) => ({ op: "INVALIDATE", range })),
          ...synced.map(([start, end]) => ({ op: "SYNC", range: [start, end], items: items.slice(start, end + 1) })),
        ];
        send(ws, 0, { ...list, ops }, "GUILD_MEMBER_LIST_UPDATE");
      }
      break;
    }
    default:
      console.error(`gateway: unhandled op ${payload.op}`);
  }
}

/** Where a stream is served: the voice server, which carries no video. */
export function streamServer(ws: Socket, key: string) {
  return { stream_key: key, guild_id: null, endpoint: voiceEndpoint(ws), token: `stream-token-${key}` };
}

export function endStream(key: string, reason: string) {
  if (!streams.delete(key)) return;
  const user = streamOf(key).user!;
  const state = voice.get(user);
  if (state) {
    state.self_stream = false;
    announce(user);
  }
  dispatch("STREAM_DELETE", { stream_key: key, unavailable: false, reason });
}
