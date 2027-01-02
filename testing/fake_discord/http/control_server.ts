// Controls for sessions, members, the audit log, logins and codecs.
import {
  ALICE,
  CHAT_INTERVAL,
  collectibleAnimations,
  GENERAL,
  refreshingTo,
  setRefreshingTo,
} from "../base/config.ts";
import { noteReads, notes, userById, users } from "../base/users.ts";
import { wireUser } from "../base/looks.ts";
import { json } from "../base/http.ts";
import {
  auditEntries,
  auditLog,
  bans,
  logAudit,
  memberNicks,
  memberRoles,
  resetMembers,
  seedAudit,
  timeouts,
} from "../chat/members.ts";
import { variedAudit } from "../chat/audit_varied.ts";
import { badgeReads } from "../chat/profiles.ts";
import {
  dispatch,
  listRequests,
  parked,
  send,
  sessionCounts,
  setSlowMs,
  slowMs,
  sockets,
} from "../gateway/gateway.ts";
import { extraMembers, membersIndexing, searchable, setMembersIndexing } from "../guild/guild.ts";
import { activityMetadataReads } from "../guild/presence.ts";
import {
  eachRemoteLogin,
  nextTicket,
  seal,
  SECOND_TICKET_CAPTCHA,
  setNextTicket,
  TICKET_CAPTCHA,
  tickets,
} from "../gateway/remote_auth.ts";
import { callAudio, previews, received } from "../voice/voice_types.ts";
import {
  dropStreamCodecUpdate,
  repairs,
  setDropStreamCodecUpdate,
  setStreamCodec,
  setStreamJitter,
  setStreamLag,
  setStreamRecording,
  streamCodec,
  watchers,
} from "../voice/streaming.ts";
import { chat, chatTick, cookieCounts, setChat } from "./diagnostics.ts";
import { changeMembers, memberUpdated } from "../guild/member_list.ts";

export async function serverControls(req: Request, path: string, origin: string, url: URL): Promise<Response | null> {
  if (path === "/_control/sessions") return Response.json(sessionCounts);
  if (path === "/_control/cookies") return Response.json(cookieCounts);
  // The servers the session connected last subscribed to.
  if (path === "/_control/subscribed") {
    const last = [...sockets].findLast((ws) => ws.data.identified);
    return Response.json([...(last?.data.subscribed ?? [])]);
  }
  if (path === "/_control/list-requests") return Response.json(listRequests);
  if (path === "/_control/note-reads") return Response.json(noteReads);
  if (path === "/_control/badge-reads") return Response.json(badgeReads);
  if (path === "/_control/activity-metadata-reads") return Response.json(activityMetadataReads);
  if (path === "/_control/collectible-animations") return Response.json(collectibleAnimations);
  if (req.method === "POST" && path === "/_control/note-elsewhere") {
    const id = url.searchParams.get("user") ?? "";
    const note = url.searchParams.get("note") ?? "";
    if (note) notes.set(id, note);
    else notes.delete(id);
    dispatch("USER_NOTE_UPDATE", { id, note });
    return new Response("changed\n");
  }
  if (path === "/_control/audit-log") return Response.json(auditLog);
  if (req.method === "POST" && path === "/_control/audit-entries") {
    const body: any = await req.json().catch(() => ({}));
    const count = Number(body.count) || 0;
    if (body.varied) {
      variedAudit(count);
      return new Response(`${auditEntries.length} entries\n`);
    }
    const start = Date.now() - count * 60_000;
    for (let n = 0; n < count; n++) {
      logAudit(72, users.dave.id, { options: { channel_id: GENERAL, count: "1" } }, users.bob.id, start + n * 60_000);
    }
    return new Response(`${auditEntries.length} entries\n`);
  }
  if (req.method === "POST" && path === "/_control/members") {
    const body: any = await req.json().catch(() => ({}));
    if (body.indexing === true) setMembersIndexing(true);
    if (body.count !== undefined) {
      const count = Number(body.count) || 0;
      if (count === 0) extraMembers.length = 0;
      for (let n = 0; n < count; n++) {
        const index = extraMembers.length + 1;
        extraMembers.push({ id: String(1300000000000000000n + BigInt(index) * 4194304000n), username: `member_${index}`, global_name: null, avatar: null });
      }
    }
    return new Response(`${searchable().length} members\n`);
  }
  if (req.method === "POST" && path === "/_control/audit-reset") {
    seedAudit();
    return new Response("ok\n");
  }
  if (req.method === "POST" && path === "/_control/bans") {
    const body: any = await req.json().catch(() => ({}));
    const count = Number(body.count) || 0;
    for (let n = 0; n < count; n++) {
      const id = String(1500000000000000000n + BigInt(bans.size + 1));
      bans.set(id, { user: wireUser({ id, username: `banned_${bans.size + 1}`, global_name: null, avatar: null }), reason: n % 2 ? null : "Raid" });
    }
    return new Response(`${bans.size} bans\n`);
  }
  if (req.method === "POST" && path === "/_control/members-reset") {
    changeMembers(() => {
      const changed = [...memberRoles.keys(), ...memberNicks.keys(), ...timeouts.keys()];
      resetMembers();
      for (const id of new Set(changed)) memberUpdated(userById.get(id)!);
    });
    return new Response("members as they were\n");
  }
  // Bob times Alice out for as many seconds as the body says, or ends it with 0.
  if (req.method === "POST" && path === "/_control/timeout-alice") {
    const seconds = Number(await req.text()) || 0;
    if (seconds > 0) timeouts.set(ALICE, new Date(Date.now() + seconds * 1000).toISOString());
    else timeouts.delete(ALICE);
    changeMembers(() => memberUpdated(users.alice));
    return new Response(seconds > 0 ? `Alice is timed out for ${seconds} s\n` : "Alice's timeout ended\n");
  }
  if (req.method === "POST" && path === "/_control/slow") {
    setSlowMs(Number(await req.text()) || 0);
    return new Response(`history and media take ${slowMs} ms\n`);
  }
  if (req.method === "POST" && path === "/_control/gateway-reconnect") {
    // Discord's op 7: the client should drop the connection and resume.
    for (const ws of sockets) {
      if (!ws.data.identified) continue;
      // Later dispatches belong to the replay, even before the old socket closes.
      parked.set(ws.data.session, { sequence: ws.data.sequence, missed: [] });
      ws.data.identified = false;
      send(ws, 7, null);
    }
    return new Response("asked gateways to reconnect\n");
  }
  if (req.method === "POST" && path === "/_control/refresh-token") {
    setRefreshingTo((await req.text()).trim());
    // Op 9, not resumable: the client identifies again, and gets the new
    // login in READY.
    for (const ws of sockets) if (ws.data.identified) send(ws, 9, false);
    return new Response("the next READY refreshes the login\n");
  }
  if (req.method === "POST" && path === "/_control/qr-scan") {
    return eachRemoteLogin(async (ws, key) => {
      ws.data.remoteAuth!.scanned = true;
      const payload = `${ALICE}:0:${users.alice.avatar}:${users.alice.username}`;
      ws.send(JSON.stringify({ op: "pending_ticket", encrypted_user_payload: await seal(key, payload) }));
    });
  }
  if (req.method === "POST" && path === "/_control/qr-confirm") {
    return eachRemoteLogin((ws, key) => {
      if (!ws.data.remoteAuth!.scanned) return;
      const ticket = `fake-ticket-${crypto.randomUUID()}`;
      tickets.set(ticket, { key, ...nextTicket });
      setNextTicket({ captchas: [], reject: false });
      ws.send(JSON.stringify({ op: "pending_login", ticket }));
      if (url.searchParams.has("close")) ws.close(1000);
    });
  }
  if (req.method === "POST" && path === "/_control/qr-captcha") {
    const captchas = [{ challenge: TICKET_CAPTCHA, solution: "solved" }];
    if (url.searchParams.has("twice")) {
      captchas.push({ challenge: SECOND_TICKET_CAPTCHA, solution: "second-solution" });
    }
    setNextTicket({ captchas, reject: url.searchParams.has("reject") });
    return new Response("the next ticket asks for a captcha\n");
  }
  if (req.method === "POST" && path === "/_control/qr-cancel") {
    return eachRemoteLogin((ws) => {
      ws.send(JSON.stringify({ op: "cancel" }));
      ws.close(1000);
    });
  }
  if (req.method === "POST" && path === "/_control/qr-expire") {
    return eachRemoteLogin((ws) => ws.close(1000));
  }
  if (path === "/_control/voice-audio") {
    return json(Object.fromEntries([...callAudio].map(([ssrc, { speaking, ...call }]) => [ssrc, { ...call, speaking: speaking.at(-1) ?? null, spoke: speaking.includes(1) }])));
  }
  if (path === "/_control/video") {
    return json({
      received: [...received.values()].map(({ key: _, socket: _socket, ...stream }) => stream),
      watchers: [...watchers.values()].map(({ timer: _, resend: _resend, repairs: _repairs, ...watcher }) => watcher),
      repairs,
      previews,
    });
  }
  if (req.method === "POST" && path === "/_control/drop-stream-codec-update") {
    setDropStreamCodecUpdate(true);
    return new Response("stream codec updates will go unanswered\n");
  }
  if (req.method === "POST" && path === "/_control/stream-codec") {
    const codec = (await req.text()).trim();
    if (codec !== "vp8" && codec !== "vp9" && codec !== "h264" && codec !== "h265" && codec !== "av1") {
      return new Response("vp8, vp9, h264, h265 or av1\n", { status: 400 });
    }
    setStreamCodec(codec);
    return new Response(`streams are ${codec}\n`);
  }
  if (req.method === "POST" && path === "/_control/stream-recording") {
    const name = (await req.text()).trim();
    if (!setStreamRecording(name)) return new Response("no such recording\n", { status: 400 });
    return new Response(`streams play ${name || "the usual recordings"}\n`);
  }
  if (req.method === "POST" && path === "/_control/stream-lag") {
    setStreamLag(Number(url.searchParams.get("ms") ?? 0));
    return new Response("stream pictures lag their sound\n");
  }
  if (req.method === "POST" && path === "/_control/stream-jitter") {
    setStreamJitter(Number(url.searchParams.get("ms") ?? 0));
    return new Response("stream sound jitters\n");
  }
  if (req.method === "POST" && path === "/_control/chat-start") {
    clearInterval(chat);
    setChat(setInterval(() => chatTick(origin), CHAT_INTERVAL));
    return new Response("chat started\n");
  }

  return null;
}
