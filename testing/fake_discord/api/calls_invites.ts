// Calls in DMs, and invites.
import { ALICE, GENERAL, GUILD, world } from "../base/config.ts";
import { users } from "../base/users.ts";
import { iso } from "../base/ids.ts";
import { wireUser } from "../base/looks.ts";
import { empty, json, notFound } from "../base/http.ts";
import { privates } from "../chat/messages.ts";
import { voice } from "../voice/voice_state.ts";
import { dispatch, sockets } from "../gateway/gateway.ts";
import { leftServer, voiceRegions } from "../guild/channels.ts";
import {
  inviteCaptcha,
  inviteForm,
  setInviteCaptcha,
  setInviteForm,
  TICKET_CAPTCHA,
} from "../gateway/remote_auth.ts";
import { calls, ring, ringable, wireCall } from "../voice/calls.ts";
import { inviteJoins, invites } from "../app/invites_events.ts";
import { envGuild } from "../app/env.ts";
import { rejoin } from "../guild/channel_list.ts";
import { guild } from "../guild/guild_wire.ts";
import { fillers } from "../seed/fillers.ts";

export async function callAndInviteRoutes(req: Request, path: string, origin: string, url: URL, method: string, login: string | null, where: () => string | undefined): Promise<Response | null> {
  let m: RegExpMatchArray | null;

  // Alice may ring her friends in a DM, and anyone in a group.
  if (method === "GET" && (m = path.match(/^\/channels\/(\d+)\/call$/))) {
    const dm = privates.get(m[1]!);
    if (!dm) return notFound("Unknown Channel", 10003);
    return json({ ringable: ringable(dm) });
  }

  if (method === "PATCH" && (m = path.match(/^\/channels\/(\d+)\/call$/))) {
    const channel = m[1]!;
    if (!privates.has(channel)) return notFound("Unknown Channel", 10003);
    const call = calls.get(channel);
    if (!call) return empty();
    const body: any = await req.json().catch(() => ({}));
    if (!voiceRegions.some((region) => region.id === body.region)) {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    call.region = body.region;
    dispatch("CALL_UPDATE", wireCall(channel));
    return empty();
  }

  // Ringing for a DM call: everyone not in it, or these people; stopping
  // rings no more, by default this account, which declines.
  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/call\/(ring|stop-ringing)$/))) {
    const channel = m[1]!;
    const call = calls.get(channel);
    const dm = privates.get(channel);
    if (!call || !dm) return notFound("Unknown Channel", 10003);
    const body: any = await req.json();
    const recipients: string[] | null = body.recipients ?? null;
    if (m[2] === "ring") {
      if (!ringable(dm)) return json({ message: "Missing Permissions", code: 50013 }, 403);
      const inCall = (user: string) => voice.get(user)?.channel === channel;
      ring(channel, (recipients ?? dm.recipients.map((user) => user.id)).filter((user) => !inCall(user)), origin);
    } else {
      for (const user of recipients ?? [ALICE]) call.ringing.delete(user);
      dispatch("CALL_UPDATE", wireCall(channel));
    }
    return empty();
  }

  // An invite to a channel of one of Alice's servers, as Discord makes
  // them: it lasts max_age seconds (a day unless asked, never with 0) and
  // works max_uses times (any number with 0). `unique` asks for a new one
  // rather than a similar one reused, which the fake never does anyway.
  // Each keeps where Alice's client said it was made, as `location`.
  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/invites$/))) {
    const server = [...(world ? world.guilds.map(envGuild) : [guild()]), ...fillers].find((known) => known.channels.some((channel) => channel.id === m![1]));
    const channel = server?.channels.find((known) => known.id === m![1] && known.type !== 4);
    if (!server || !channel) return notFound("Unknown Channel", 10003);
    const body: any = await req.json().catch(() => ({}));
    if (body.unique !== undefined && typeof body.unique !== "boolean") {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    const maxAge = body.max_age ?? 86400;
    const maxUses = body.max_uses ?? 0;
    if (!Number.isInteger(maxAge) || maxAge < 0 || maxAge > 5184000 || !Number.isInteger(maxUses) || maxUses < 0 || maxUses > 100) {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    const now = Date.now();
    const code = Array.from({ length: 8 }, () => "abcdefghijkmnopqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789"[Math.floor(Math.random() * 57)]).join("");
    const invite = {
      type: 0,
      code,
      inviter: wireUser(users.alice),
      max_age: maxAge,
      created_at: iso(now),
      expires_at: maxAge === 0 ? null : iso(now + maxAge * 1000),
      guild: { id: server.id, name: server.properties.name, icon: server.properties.icon, splash: null, banner: null, description: null, features: [], verification_level: 0, vanity_url_code: null, nsfw_level: 0, premium_subscription_count: 0 },
      guild_id: server.id,
      channel: { id: channel.id, type: channel.type, name: channel.name },
      uses: 0,
      max_uses: maxUses,
      temporary: body.temporary === true,
    };
    invites.push({ ...invite, location: where() });
    const { guild: _, channel: wire, ...rest } = invite;
    dispatch("INVITE_CREATE", { ...rest, channel_id: wire.id, guild_id: server.id });
    return json(invite);
  }

  // Resolving an invite before joining by it, and joining. The invite is
  // one Alice made, or "server" for "Server"'s #general. Joining "Server"
  // after leaving it brings her back; joining a server she's in does
  // nothing more, as on Discord, which answers that she isn't new.
  const knownInvite = (code: string) => {
    const made = invites.find((invite) => invite.code === code) as any;
    if (made) {
      const { location: _, ...invite } = made;
      return invite;
    }
    if (code !== "server") return undefined;
    const server = guild();
    return {
      type: 0,
      code,
      inviter: null,
      expires_at: null,
      guild: { id: GUILD, name: server.properties.name, icon: server.properties.icon, splash: null, banner: null, description: null, features: [], verification_level: 0, vanity_url_code: "server", nsfw_level: 0, premium_subscription_count: 0 },
      guild_id: GUILD,
      channel: { id: GENERAL, type: 0, name: "general" },
    };
  };
  if ((m = path.match(/^\/invites\/([\w-]+)$/)) && (method === "GET" || method === "POST")) {
    const invite = knownInvite(m[1]!);
    if (!invite) return notFound("Unknown Invite", 10006);
    if (method === "GET") {
      return json({ ...invite, approximate_member_count: Object.keys(users).length, approximate_presence_count: 3 });
    }
    const body: any = await req.json().catch(() => ({}));
    const live = [...sockets].some((ws) => ws.data.identified && ws.data.session === body.session_id);
    if (!live) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    if (inviteCaptcha) {
      const solved = req.headers.get("x-captcha-key") === "solved"
        && req.headers.get("x-captcha-rqtoken") === TICKET_CAPTCHA.captcha_rqtoken
        && req.headers.get("x-captcha-session-id") === TICKET_CAPTCHA.captcha_session_id;
      if (!solved) return json(TICKET_CAPTCHA, 400);
      setInviteCaptcha(false);
    }
    let context: unknown;
    try {
      context = JSON.parse(atob(req.headers.get("x-context-properties") ?? ""));
    } catch {
      context = null;
    }
    inviteJoins.push({ code: invite.code, session_id: body.session_id, context });
    const newMember = invite.guild.id === GUILD && leftServer;
    if (newMember) rejoin();
    const form = inviteForm;
    setInviteForm(false);
    return json({ ...invite, new_member: newMember, show_verification_form: form });
  }

  return null;
}
