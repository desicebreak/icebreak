// Starts the HTTP and websocket server.
import { args, GENERAL, GUILD, HEARTBEAT_INTERVAL, world } from "./base/config.ts";
import { serveFile, unknown } from "./base/http.ts";
import { byId, privates } from "./chat/messages.ts";
import {
  parked,
  sendGateway,
  sessions,
  setSessions,
  slowMs,
  sockets,
  type SocketData,
} from "./gateway/gateway.ts";
import { DETECTABLE_GAMES } from "./guild/presence.ts";
import { widgetImage } from "./api/server_profile.ts";
import { detectable } from "./guild/games.ts";
import { REMOTE_AUTH_TIMEOUT_MS, remoteAuthMessage, remoteLogins } from "./gateway/remote_auth.ts";
import { resumedKeys, voiceRecovery, voiceSockets } from "./voice/voice_types.ts";
import { filmers, stopCamera } from "./voice/cameras.ts";
import { watchers } from "./voice/streaming.ts";
import { voiceMessage } from "./voice/voice_gateway.ts";
import { gatewayMessage } from "./gateway/client_messages.ts";
import { GENERIC_CONTROLS } from "./app/env.ts";
import { forwardMisses, forwards, historyRequests, mediaRequests, withDeviceCookie } from "./http/diagnostics.ts";
import { general } from "./seed/read_state.ts";
import { api } from "./api/index.ts";
import { pictureRoutes } from "./http/pictures.ts";
import { accountControls } from "./http/control_account.ts";
import { voiceControls } from "./http/control_voice.ts";
import { serverControls } from "./http/control_server.ts";
import { cdnRoutes } from "./http/cdn.ts";
import { cdnFaults, faulty } from "./http/cdn_faults.ts";
import { postControls } from "./http/control_posts.ts";
import { inspectControls } from "./http/control_inspect.ts";
import { loadControls } from "./http/control_load.ts";
import { signInControls } from "./api/sign_in.ts";

const server = Bun.serve<SocketData>({
  hostname: args.host,
  port: Number(args.port),
  async fetch(req, server) {
    const url = new URL(req.url);
    const path = url.pathname;
    const origin = url.origin;
    if (world && path.startsWith("/_control/") && !GENERIC_CONTROLS.has(path.slice("/_control/".length))) {
      return new Response("not in this environment\n", { status: 400 });
    }
    if (path === "/_control/media-requests") {
      if (req.method === "POST") Object.assign(mediaRequests, { avatars: 0, previews: 0 });
      return Response.json(mediaRequests);
    }
    if (path === "/_control/history") {
      if (req.method === "POST") historyRequests.length = 0;
      return Response.json(historyRequests);
    }
    if (path === "/_control/forwards") return Response.json(forwards);
    if (path === "/_control/forward-misses") {
      forwardMisses.left = Number(await req.text());
      return Response.json(forwardMisses);
    }
    if (path === "/_control/cdn-faults") return cdnFaults(req, url);
    if (req.method === "GET") {
      if (/^\/(icons|avatars|banners|embed\/avatars|guilds)\//.test(path)) mediaRequests.avatars++;
      if (/^\/(attachments|media\/attachments|external)\//.test(path)) mediaRequests.previews++;
    }
    // Slowed, so loading states can be seen: history, attachments and links' pictures.
    if (slowMs > 0 && req.method === "GET" && (/\/channels\/\d+\/messages$/.test(path) || path.startsWith("/attachments/") || path.startsWith("/external/"))) {
      await Bun.sleep(slowMs);
    }
    if (path === "/" && req.headers.get("upgrade")?.toLowerCase() === "websocket") {
      const compress = url.searchParams.get("compress");
      if (compress && compress !== "zlib-stream") {
        return new Response("only zlib-stream compression is supported", { status: 400 });
      }
      const session = `fake-session-${setSessions(sessions + 1)}`;
      if (server.upgrade(req, { data: { sequence: 0, identified: false, session, origin, zlib: compress === "zlib-stream" } })) {
        return undefined;
      }
      return new Response("upgrade failed", { status: 400 });
    }
    if (path === "/remote-auth/" && req.headers.get("upgrade")?.toLowerCase() === "websocket") {
      if (req.headers.get("origin") !== "https://discord.com") return new Response("bad origin", { status: 403 });
      if (server.upgrade(req, { data: { sequence: 0, identified: false, session: "", origin, remoteAuth: {} } })) {
        return undefined;
      }
      return new Response("upgrade failed", { status: 400 });
    }
    if (path === "/voice/" && req.headers.get("upgrade")?.toLowerCase() === "websocket") {
      if (voiceRecovery.rateLimit && voiceRecovery.resumes > 0) {
        voiceRecovery.limited++;
        return new Response("rate limited", { status: 429, headers: { "Retry-After": "60" } });
      }
      if (server.upgrade(req, { data: { sequence: 0, identified: false, session: "", origin, voice: true } })) {
        return undefined;
      }
      return new Response("upgrade failed", { status: 400 });
    }
    const widget = req.method === "GET" ? widgetImage(path, url) : null;
    if (widget) return widget;
    if (path.startsWith("/api/v9/")) {
      const response = await api(req, path.slice("/api/v9".length), origin);
      return withDeviceCookie(req, response);
    }
    if (req.method === "GET" && path.startsWith("/attachments/")) {
      return faulty(serveFile(path.slice("/attachments/".length), url, req.headers.get("range")));
    }
    // The games Discord detects, from its CDN as the desktop client asks:
    // with the version it has, the answer is that it's unchanged.
    if (req.method === "GET" && path === "/detectables/games-v1.json") {
      const etag = 'W/"fixture-games"';
      if (req.headers.get("if-none-match") === etag) return new Response(null, { status: 304, headers: { etag } });
      return Response.json([...DETECTABLE_GAMES, ...detectable], { headers: { etag } });
    }
    for (const routes of [pictureRoutes, accountControls, voiceControls, serverControls, cdnRoutes, postControls, inspectControls, loadControls, signInControls]) {
      const response = await routes(req, path, origin, url);
      if (response) return response;
    }
    return unknown(req, path);
  },
  websocket: {
    open(ws) {
      if (ws.data.remoteAuth) {
        remoteLogins.add(ws);
        ws.data.remoteAuth.timer = setTimeout(() => ws.close(1000), REMOTE_AUTH_TIMEOUT_MS);
        ws.send(JSON.stringify({ op: "hello", heartbeat_interval: HEARTBEAT_INTERVAL, timeout_ms: REMOTE_AUTH_TIMEOUT_MS }));
        return;
      }
      if (ws.data.voice) {
        voiceSockets.add(ws);
        ws.send(JSON.stringify({ op: 8, d: { heartbeat_interval: 13_750 } }));
        return;
      }
      sockets.add(ws);
      sendGateway(
        ws,
        JSON.stringify({
          op: 10,
          d: { heartbeat_interval: HEARTBEAT_INTERVAL, _trace: ['["fake-gateway",{"micros":0}]'] },
          s: null,
          t: null,
        }),
      );
    },
    message(ws, message) {
      if (ws.data.remoteAuth) {
        const text = typeof message === "string" ? message : new TextDecoder().decode(message);
        remoteAuthMessage(ws, text).catch((error) => {
          console.error(`remote login: ${error}`);
          ws.close(4000, "bad message");
        });
        return;
      }
      if (ws.data.voice) {
        if (typeof message === "string") voiceMessage(ws, message);
        return;
      }
      gatewayMessage(ws, typeof message === "string" ? message : new TextDecoder().decode(message));
    },
    close(ws, code) {
      if (ws.data.remoteAuth) {
        clearTimeout(ws.data.remoteAuth.timer);
        remoteLogins.delete(ws);
        return;
      }
      // A dropped viewer's video goes on for its resume, which takes its SSRC.
      const resumed = [...voiceSockets].some((other) => other !== ws && other.data.ssrc === ws.data.ssrc);
      if (ws.data.voice && ws.data.ssrc && !ws.data.dropped && !resumed) clearInterval(watchers.get(ws.data.ssrc)?.timer);
      if (ws.data.voice && ws.data.ssrc) for (const name of ws.data.cameras ?? []) stopCamera(ws, filmers[name]!.ssrc + 1);
      if (ws.data.voice && ws.data.ssrc && ws.data.callKey) resumedKeys.set(ws.data.ssrc, ws.data.callKey);
      voiceSockets.delete(ws);
      sockets.delete(ws);
      if (!ws.data.voice && !ws.data.stream && ws.data.identified && code !== 1000 && code !== 1001) {
        parked.set(ws.data.session, { sequence: ws.data.sequence, missed: [] });
      }
    },
  },
});

console.error(
  `fake Discord on http://${server.hostname}:${server.port} ` +
    (world
      ? `(${args.env}: ${world.guilds.length} servers, ${privates.size} DMs, ${byId.size} messages)`
      : `(${general.length} messages in #general ${GENERAL}, server ${GUILD})`),
);
