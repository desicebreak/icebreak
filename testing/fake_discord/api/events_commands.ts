// Scheduled events, gifts, commands, interactions, connections and uploads.
import { ALICE, GUILD } from "../base/config.ts";
import { users } from "../base/users.ts";
import { wireUser } from "../base/looks.ts";
import { empty, json, notFound, unknown } from "../base/http.ts";
import { guildOf, nextId } from "../chat/messages.ts";
import { connectionChanges, connections, oauthTokens } from "../chat/request_logs.ts";
import { dispatch, sockets } from "../gateway/gateway.ts";
import { answerInteraction, formsOpened, interactionsSent } from "../app/interactions.ts";
import { commandIndexRoute, fileIndexes } from "../app/commands.ts";
import {
  eventInterest,
  eventInterested,
  eventSubscription,
  GIFT_CODE,
  giftRedeems,
  madeEvents,
  OAUTH_APP,
  oauthAuthorizations,
  PAID_GIFT_CODE,
  SCHEDULED_EVENT,
  scheduledEvent,
  setEventInterested,
  setUploadCount,
  uploadCount,
  uploads,
} from "../app/invites_events.ts";
import { aliceMay } from "../guild/permissions.ts";
import { guildChannels } from "../guild/channel_list.ts";
import { statusBot } from "../app/external.ts";

export async function eventAndCommandRoutes(req: Request, path: string, origin: string, url: URL, method: string, login: string | null, where: () => string | undefined): Promise<Response | null> {
  let m: RegExpMatchArray | null;

  // The scheduled event in "Server"'s Lounge, from its link, and Alice's
  // interest in it: marking it fires the gateway event Discord sends.
  if (method === "GET" && path === "/users/@me/scheduled-events") {
    const asked = url.searchParams.getAll("guild_ids").includes(GUILD);
    return json(asked && eventInterested ? [eventSubscription()] : []);
  }
  if (method === "GET" && (m = path.match(/^\/guilds\/(\d+)\/scheduled-events\/(\d+)$/))) {
    const made = madeEvents.find((event) => m![1] === GUILD && event.id === m![2]);
    if (made) return json({ ...made, user_count: 1 });
    if (m[1] !== GUILD || m[2] !== SCHEDULED_EVENT) return notFound("Unknown Guild Scheduled Event", 10070);
    // Discord counts the interested only when asked to.
    const counted = url.searchParams.get("with_user_count") === "true";
    return json({ ...scheduledEvent(), ...(counted ? { user_count: eventInterested ? 8 : 7 } : {}) });
  }
  // A new event, which the gateway tells everyone of. Creating one takes
  // Create Events (1 << 44).
  if (method === "POST" && (m = path.match(/^\/guilds\/(\d+)\/scheduled-events$/))) {
    if (m[1] !== GUILD) return notFound("Unknown Guild", 10004);
    if (!aliceMay(44)) return json({ message: "Missing Permissions", code: 50013 }, 403);
    const body: any = await req.json().catch(() => ({}));
    const invalid = (field: string, message: string) =>
      json({ message: "Invalid Form Body", code: 50035, errors: { [field]: { _errors: [{ code: "BASE_TYPE_BAD_VALUE", message }] } } }, 400);
    if (typeof body.name !== "string" || !body.name || body.name.length > 100) return invalid("name", "Must be between 1 and 100 in length.");
    if (body.privacy_level !== 2) return invalid("privacy_level", "Value must be one of {2}.");
    const starts = Date.parse(body.scheduled_start_time);
    if (!(starts > Date.now())) return invalid("scheduled_start_time", "Cannot schedule event in the past.");
    if (body.scheduled_end_time && !(Date.parse(body.scheduled_end_time) > starts)) return invalid("scheduled_end_time", "End time must be after start time.");
    if (body.entity_type === 3) {
      if (!body.entity_metadata?.location) return invalid("entity_metadata", "This field is required");
      if (!body.scheduled_end_time) return invalid("scheduled_end_time", "This field is required");
    } else {
      const type = { 1: 13, 2: 2 }[body.entity_type as 1 | 2];
      if (!guildChannels().some((known: any) => known.id === body.channel_id && known.type === type)) return invalid("channel_id", "Invalid channel");
    }
    const event = {
      id: nextId(Date.now()),
      guild_id: GUILD,
      channel_id: body.channel_id ?? null,
      creator_id: ALICE,
      creator: wireUser(users.alice),
      name: body.name,
      description: body.description ?? null,
      scheduled_start_time: body.scheduled_start_time,
      scheduled_end_time: body.scheduled_end_time ?? null,
      privacy_level: 2,
      status: 1,
      entity_type: body.entity_type,
      entity_id: null,
      entity_metadata: body.entity_metadata ?? null,
      image: null,
      recurrence_rule: null,
      guild_scheduled_event_exceptions: [],
    };
    madeEvents.push(event);
    dispatch("GUILD_SCHEDULED_EVENT_CREATE", event);
    return json(event);
  }
  if ((m = path.match(/^\/guilds\/(\d+)\/scheduled-events\/(\d+)\/users\/@me$/)) && (method === "PUT" || method === "DELETE")) {
    if (m[1] !== GUILD || m[2] !== SCHEDULED_EVENT) return notFound("Unknown Guild Scheduled Event", 10070);
    const body: any = method === "PUT" ? await req.json().catch(() => ({})) : {};
    if (method === "PUT" && body.response !== 0 && body.response !== 1) {
      return json({ message: "Invalid Form Body", code: 50035, errors: { response: { _errors: [{ code: "BASE_TYPE_REQUIRED", message: "This field is required" }] } } }, 400);
    }
    setEventInterested(method === "PUT" && body.response === 1);
    eventInterest.push({ event: SCHEDULED_EVENT, interested: eventInterested, response: body.response ?? null });
    dispatch(method === "PUT" ? "GUILD_SCHEDULED_EVENT_USER_ADD" : "GUILD_SCHEDULED_EVENT_USER_REMOVE", { guild_scheduled_event_id: SCHEDULED_EVENT, guild_scheduled_event_exception_id: null, user_id: ALICE, guild_id: GUILD, response: body.response ?? 1 });
    if (method === "DELETE") return empty();
    return json(eventSubscription(body.response));
  }

  // Resolving a gift before redeeming it, and redeeming it. The gift is
  // Bob's Nitro; redeeming it a second time is refused, as on Discord. A
  // second gift needs a payment source, which only Discord's client sends.
  if ((m = path.match(/^\/entitlements\/gift-codes\/([\w-]+)(\/redeem)?$/)) && (method === "GET" || method === "POST")) {
    const code = m[1];
    if (code !== GIFT_CODE && code !== PAID_GIFT_CODE) return notFound("Unknown Gift Code", 10038);
    const redeemed = giftRedeems.some((redeem) => redeem.code === code);
    if (method === "GET" && !m[2]) {
      const withPlan = new URL(req.url).searchParams.get("with_subscription_plan") === "true";
      return json({
        code,
        sku_id: "521847234246082599",
        application_id: "521842831262875670",
        uses: redeemed ? 1 : 0,
        max_uses: 1,
        redeemed,
        expires_at: null,
        ...(code === PAID_GIFT_CODE ? { flags: 1 } : {}),
        user: wireUser(users.bob),
        store_listing: { id: "521848044908576803", summary: " ", sku: { id: "521847234246082599", type: 5, name: "Nitro", slug: "nitro" } },
        ...(withPlan ? { subscription_plan: { id: "642251038925127690", name: "Nitro Monthly", interval: 1, interval_count: 1 } } : {}),
        subscription_plan_id: "642251038925127690",
      });
    }
    if (method === "POST" && m[2]) {
      if (redeemed) return json({ message: "This gift has been redeemed already.", code: 50050 }, 400);
      const body: any = await req.json().catch(() => ({}));
      const channel = body.channel_id ?? null;
      giftRedeems.push({
        code,
        channel_id: channel,
        gateway_checkout_context: "gateway_checkout_context" in body ? body.gateway_checkout_context : "missing",
      });
      const entitlement = { id: "521900000000000001", type: 6, sku_id: "521847234246082599", application_id: "521842831262875670", user_id: ALICE, deleted: false, starts_at: null, ends_at: null, gift_code_flags: 0 };
      dispatch("ENTITLEMENT_CREATE", entitlement);
      dispatch("GIFT_CODE_UPDATE", { code, sku_id: "521847234246082599", uses: 1, ...(channel ? { channel_id: channel, ...guildOf(channel) } : {}) });
      return json(entitlement);
    }
    return unknown(req, path);
  }

  // Apps' commands, once Alice types "/"; see "Commands" in the header.
  const commandIndex = commandIndexRoute(method, path);
  if (commandIndex) return commandIndex;

  // Alice uses Status Bot's controls; see "Interactions" in the header.
  if (method === "POST" && path === "/interactions") {
    // JSON only: Discord's client uploads files first (POST
    // /channels/{id}/attachments), then names them in data.attachments by
    // uploaded_filename, as a message does.
    if (!(req.headers.get("content-type") ?? "").startsWith("application/json")) {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    const body: any = await req.json().catch(() => ({}));
    const files = new Map<string, Blob>();
    for (const file of body.data?.attachments ?? []) {
      const upload = uploads.get(file.uploaded_filename);
      if (typeof file.id === "string" && upload?.data && upload.filename === file.filename) {
        files.set(file.id, new File([upload.data], upload.filename));
        uploads.delete(file.uploaded_filename);
      }
    }
    const live = [...sockets].some((ws) => ws.data.identified && ws.data.session === body.session_id);
    const form = body.type !== 5 || formsOpened.has(body.data?.id);
    // Each attachment named was uploaded, an option or file upload names
    // one by its index, a number, and a command is named whole.
    const named = (body.data?.attachments ?? []).every((file: any) => files.has(file.id))
      && fileIndexes(body.data).every((index) => typeof index === "number" && files.has(String(index)));
    const command = ![2, 4].includes(body.type) || (typeof body.data?.id === "string" && typeof body.data?.name === "string");
    if (!live || typeof body.nonce !== "string" || ![2, 3, 4, 5].includes(body.type) || !form || !named || !command) {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    if (body.application_id !== statusBot.id) return notFound("Unknown Application", 10002);
    interactionsSent.push({ ...body, ...(files.size ? { files: [...files].map(([index, file]) => ({ index, name: (file as globalThis.File).name, size: file.size })) } : {}) });
    const id = nextId(Date.now());
    setTimeout(() => answerInteraction(body, id, origin, files), 0);
    return empty();
  }

  // Settings' Connected Apps.
  if (method === "GET" && path === "/users/@me/connections") return json(connections);
  if ((m = path.match(/^\/users\/@me\/connections\/([a-z-]+)\/([^/]+)$/)) && (method === "PATCH" || method === "DELETE")) {
    const at = connections.findIndex((linked) => linked.type === m![1] && linked.id === decodeURIComponent(m![2]));
    if (at < 0) return notFound("Unknown Connection", 10017);
    const body: any = method === "PATCH" ? await req.json().catch(() => ({})) : null;
    connectionChanges.push({ method, path, body });
    if (method === "DELETE") {
      connections.splice(at, 1);
    } else {
      // Discord's client sends a boolean; the list answers a number.
      if (typeof body.visibility === "boolean") connections[at].visibility = body.visibility ? 1 : 0;
      if (typeof body.show_activity === "boolean") connections[at].show_activity = body.show_activity;
    }
    dispatch("USER_CONNECTIONS_UPDATE", {});
    return method === "DELETE" ? empty() : json(connections[at]);
  }
  if (method === "GET" && (m = path.match(/^\/connections\/([a-z-]+)\/authorize$/))) {
    return json({ url: `https://auth.example/${m[1]}?state=fake-state` });
  }
  if (method === "GET" && path === "/oauth2/tokens") return json(oauthTokens);
  if (method === "DELETE" && (m = path.match(/^\/oauth2\/tokens\/(\d+)$/))) {
    const at = oauthTokens.findIndex((token) => token.id === m![1]);
    if (at < 0) return notFound("Unknown Token", 10012);
    connectionChanges.push({ method, path, body: null });
    oauthTokens.splice(at, 1);
    return empty();
  }

  // Authorizing Alien App from its link: the preview its dialog shows,
  // and making it, in the server picked.
  if (path === "/oauth2/authorize" && (method === "GET" || method === "POST")) {
    if (url.searchParams.get("client_id") !== OAUTH_APP) return notFound("Unknown Application", 10002);
    const scope = url.searchParams.get("scope") ?? "";
    const scopes = scope.split(/\s+/).filter(Boolean);
    const integrationType = Number(url.searchParams.get("integration_type") ?? 0);
    if (method === "GET") {
      return json({
        application: { id: OAUTH_APP, name: "Alien App", description: "Beams messages up.", icon: null, bot_public: true },
        user: wireUser(users.alice),
        authorized: oauthAuthorizations.length > 0,
        integration_type: integrationType,
        redirect_uri: url.searchParams.get("redirect_uri"),
        ...(scopes.includes("bot") ? { bot: { id: OAUTH_APP, username: "alienapp", global_name: "Alien App", avatar: null, discriminator: "0", public_flags: 0, bot: true } } : {}),
        ...(integrationType === 0 && scopes.some((asked) => ["bot", "applications.commands", "webhook.incoming"].includes(asked)) ? { guilds: [
          { id: GUILD, name: "Server", icon: null, mfa_level: 0, permissions: "40" },
          { id: "1400000000000000200", name: "Elsewhere", icon: null, mfa_level: 0, permissions: "1048576" },
        ] } : {}),
      });
    }
    const body: any = await req.json().catch(() => ({}));
    if (body.authorize !== true) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    oauthAuthorizations.push({ query: url.search.slice(1), client_id: OAUTH_APP, scope, guild_id: body.guild_id ?? null, permissions: body.permissions ?? null, integration_type: body.integration_type ?? 0 });
    const redirect = url.searchParams.get("redirect_uri");
    const state = url.searchParams.get("state");
    // Discord's client reads `location`; without a redirect it's Discord's
    // own "authorized" page.
    return json({ location: redirect ? `${redirect}?code=fake-auth-code${state ? `&state=${state}` : ""}` : "https://discord.com/oauth2/authorized" });
  }

  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/attachments$/))) {
    const body: any = await req.json();
    const attachments = (body.files ?? []).map((file: any) => {
      const name = `uploads/${setUploadCount(uploadCount + 1)}/${file.filename}`;
      uploads.set(name, { filename: file.filename });
      return {
        id: file.id,
        upload_url: `${origin}/_upload/${name}`,
        upload_filename: name,
      };
    });
    return json({ attachments });
  }

  // Signs attached files' addresses again, 50 at most, whatever they're of;
  // the rest of an address stays.
  if (method === "POST" && path === "/attachments/refresh-urls") {
    const asked: string[] = (await req.json().catch(() => ({}))).attachment_urls ?? [];
    if (!asked.length || asked.length > 50) {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    return json({
      refreshed_urls: asked.map((original) => {
        const refreshed = new URL(original);
        refreshed.searchParams.set("ex", "7fffffff");
        refreshed.searchParams.set("is", "60000000");
        refreshed.searchParams.set("hm", "0".repeat(64));
        return { original, refreshed: refreshed.toString() };
      }),
    });
  }

  if (method === "DELETE" && path.startsWith("/attachments/")) {
    uploads.delete(decodeURIComponent(path.slice("/attachments/".length)));
    return empty();
  }

  return null;
}
