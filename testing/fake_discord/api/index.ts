// The REST API: its first routes, then each area's routes in order.
import { apiToken, SECOND_TOKEN, TOKEN } from "../base/config.ts";
import { json, unknown } from "../base/http.ts";
import { heldForMfa, mfa, needsMfa } from "../guild/guild.ts";
import { invalidRemoteTicket, seal, tickets } from "../gateway/remote_auth.ts";
import { serverManagingRoutes } from "./server_managing.ts";
import { serverSettingsRoutes } from "./server_settings.ts";
import { serverProfileRoutes } from "./server_profile.ts";
import { serverPeopleRoutes } from "./server_people.ts";
import { serverExpressionsRoutes } from "./server_expressions.ts";
import { serverTagRoutes } from "./server_tag.ts";
import { soundboardProfilesRoutes } from "./soundboard_profiles.ts";
import { profileTabsRoutes } from "./profile_tabs.ts";
import { messageRoutes } from "./messages.ts";
import { threadRoutes } from "./threads_and_reads.ts";
import { accountRoutes } from "./account.ts";
import { channelRoutes } from "./channels.ts";
import { moderationRoutes } from "./moderation.ts";
import { callAndInviteRoutes } from "./calls_invites.ts";
import { eventAndCommandRoutes } from "./events_commands.ts";
import { savedMessageRoutes } from "./saved_messages.ts";
import { reportingRoutes } from "./reporting.ts";
import { signInRoutes } from "./sign_in.ts";

export async function api(req: Request, path: string, origin: string): Promise<Response> {
  // A Rich Presence application and its images. Games leave out their name
  // and name images by key, which the client turns into the application's
  // name and image ids before the presence goes to the gateway.
  if (req.method === "GET" && path === "/oauth2/applications/123456789012345678/rpc") {
    return json({ id: "123456789012345678", name: "Fixture Game" });
  }
  if (req.method === "GET" && path === "/oauth2/applications/123456789012345678/assets") {
    return json([{ id: "123456789012345679", name: "game_cover", type: 1 }]);
  }
  // Images given by address: the media proxy's path for each.
  if (req.method === "POST" && path === "/applications/123456789012345678/external-assets") {
    const body: any = await req.json().catch(() => ({}));
    const urls: string[] = Array.isArray(body.urls) ? body.urls : [];
    return json(urls.map(url => ({ url, external_asset_path: `external/fixture/${url.replace("://", "/")}` })));
  }
  // A confirmed remote login's ticket, traded for the login without one.
  if (req.method === "POST" && path === "/users/@me/remote-auth/login") {
    const body: any = await req.json().catch(() => ({}));
    const ticket = tickets.get(String(body.ticket));
    if (!ticket) return invalidRemoteTicket();
    const next = ticket.captchas[0];
    if (next) {
      const { challenge, solution } = next;
      const solved = req.headers.get("x-captcha-key") === solution
        && req.headers.get("x-captcha-rqtoken") === challenge.captcha_rqtoken
        && req.headers.get("x-captcha-session-id") === challenge.captcha_session_id;
      if (!solved) return json(challenge, 400);
      ticket.captchas.shift();
      if (ticket.captchas[0]) return json(ticket.captchas[0].challenge, 400);
    }
    tickets.delete(String(body.ticket));
    if (ticket.reject) return invalidRemoteTicket();
    return json({ encrypted_token: await seal(ticket.key, TOKEN) });
  }
  const signingIn = await signInRoutes(req, path);
  if (signingIn) return signingIn;
  const login = req.headers.get("authorization");
  if (login !== apiToken && login !== SECOND_TOKEN) {
    return json({ message: "401: Unauthorized", code: 0 }, 401);
  }
  const url = new URL(req.url);
  const method = req.method;
  let m: RegExpMatchArray | null;

  if (needsMfa(method, path)) {
    const held = heldForMfa(req);
    if (held) return held;
  }
  if (method === "POST" && path === "/mfa/finish") {
    const body: any = await req.json().catch(() => ({}));
    const [type, data] = [String(body.mfa_type), String(body.data ?? "")];
    mfa.tried.push({ mfa_type: type, data });
    if (!mfa.tickets.has(String(body.ticket))) return json({ message: "Invalid two-factor auth ticket", code: 60006 }, 400);
    const right = type === "password" ? data === "password" : type === "backup" ? data === "12345678" : data === mfa.code;
    if (!mfa.methods.includes(type) || !right) return json({ message: "Invalid two-factor code", code: 60008 }, 400);
    mfa.tickets.delete(String(body.ticket));
    const token = `mfa-token-${mfa.tried.length}`;
    mfa.tokens.add(token);
    return json({ token });
  }
  if (method === "POST" && path === "/auth/mfa/sms/send") {
    return json({ phone: "******1234" });
  }

  // Friend requests: sending one, or accepting one, from where Discord's
  // client does it, which it says in X-Context-Properties.
  const where = () => {
    try {
      return JSON.parse(atob(req.headers.get("x-context-properties") ?? "")).location as string | undefined;
    } catch {
      return undefined;
    }
  };

  for (const routes of [serverManagingRoutes, serverSettingsRoutes, serverProfileRoutes, serverPeopleRoutes, serverExpressionsRoutes, serverTagRoutes, soundboardProfilesRoutes, profileTabsRoutes, messageRoutes, threadRoutes, accountRoutes, channelRoutes, moderationRoutes, callAndInviteRoutes, eventAndCommandRoutes, savedMessageRoutes, reportingRoutes]) {
    const response = await routes(req, path, origin, url, method, login, where);
    if (response) return response;
  }
  return unknown(req, path);
}
