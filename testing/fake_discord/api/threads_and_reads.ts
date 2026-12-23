// Typing, acknowledgements, recipients, pins, search and threads.
import { ALICE, FORUM, GUILD, world } from "../base/config.ts";
import { userById, users } from "../base/users.ts";
import { iso } from "../base/ids.ts";
import { wireUser } from "../base/looks.ts";
import { empty, json, notFound } from "../base/http.ts";
import { member, memberRoles } from "../chat/members.ts";
import {
  byId,
  guildOf,
  messages,
  nextId,
  post,
  privates,
  wirePrivate,
  type Message,
} from "../chat/messages.ts";
import {
  announceThread,
  joinThread,
  leaveThread,
  makeThread,
  takeUploads,
  threadActivity,
  threadNameError,
  threads,
  visibleThread,
  wireThread,
  wireThreadMember,
} from "../chat/threads.ts";
import { FORUM_TAGS, forumRequiresTag, makePost } from "../chat/forum.ts";
import {
  postDataRequests,
  threadCreates,
  threadMemberRequests,
  threadSearches,
} from "../chat/request_logs.ts";
import { dispatch } from "../gateway/gateway.ts";
import { aliceMay } from "../guild/permissions.ts";
import { acks, manualAcks, typed } from "../http/diagnostics.ts";
import { dispatched, wireMessage } from "../chat/wire_message.ts";
import { indexed, searches, searchFilter, searchPage, stillIndexing } from "../chat/search.ts";
import { noticeThread } from "../chat/thread_notices.ts";
import { pins } from "../seed/history.ts";
import { readStates } from "../seed/read_state.ts";

export async function threadRoutes(req: Request, path: string, origin: string, url: URL, method: string, login: string | null, where: () => string | undefined): Promise<Response | null> {
  let m: RegExpMatchArray | null;

  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/typing$/))) {
    if (!messages.has(m[1]!)) return notFound("Unknown Channel", 10003);
    typed.push(m[1]!);
    return empty();
  }

  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/messages\/(\d+)\/ack$/))) {
    if (!messages.has(m[1]!)) return notFound("Unknown Channel", 10003);
    const body: any = await req.json().catch(() => ({}));
    // Mark Unread: the read message goes back, with the mentions after it.
    if (body.manual === true) {
      const mentions = Number(body.mention_count ?? 0);
      readStates.set(m[1]!, { last: m[2]!, mentions });
      manualAcks.push({ channel_id: m[1]!, message_id: m[2]!, mention_count: mentions });
      dispatch("MESSAGE_ACK", { channel_id: m[1], message_id: m[2], version: readStates.version, manual: true, mention_count: mentions });
      return json({ token: null });
    }
    readStates.set(m[1]!, { last: m[2]!, mentions: 0 });
    acks.push([m[1]!]);
    dispatch("MESSAGE_ACK", { channel_id: m[1], message_id: m[2], version: readStates.version, mention_count: 0 });
    return json({ token: null });
  }

  if (method === "POST" && path === "/read-states/ack-bulk") {
    const body: any = await req.json();
    const reads: any[] = body.read_states;
    if (!Array.isArray(reads) || reads.length === 0 || reads.length > 100
        || reads.some((read) => typeof read.channel_id !== "string" || typeof read.message_id !== "string")) {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    for (const read of reads) {
      if (!messages.has(read.channel_id)) continue;
      readStates.set(read.channel_id, { last: read.message_id, mentions: 0 });
      dispatch("MESSAGE_ACK", { channel_id: read.channel_id, message_id: read.message_id, version: readStates.version, mention_count: 0 });
    }
    acks.push(reads.map((read) => read.channel_id));
    return empty();
  }

  // Adding someone to a group DM.
  if (method === "PUT" && (m = path.match(/^\/channels\/(\d+)\/recipients\/(\d+)$/))) {
    const channel = privates.get(m[1]!);
    const user = userById.get(m[2]!);
    if (channel?.type !== 3) return notFound("Unknown Channel", 10003);
    if (!user) return notFound("Unknown User", 10013);
    if (channel.recipients.length >= 9) return json({ message: "Maximum number of recipients reached (10)", code: 30014 }, 400);
    if (!channel.recipients.includes(user)) {
      channel.recipients.push(user);
      dispatch("CHANNEL_RECIPIENT_ADD", { channel_id: m[1]!, user: wireUser(user) });
      dispatch(
        "MESSAGE_CREATE",
        dispatched(post(m[1]!, users.alice, "", Date.now(), { type: 1, mentions: [user] }), origin),
      );
    }
    return new Response(null, { status: 204 });
  }

  // Removing someone from a group DM (owner only).
  if (method === "DELETE" && (m = path.match(/^\/channels\/(\d+)\/recipients\/(\d+)$/))) {
    const channel = privates.get(m[1]!);
    const user = userById.get(m[2]!);
    if (channel?.type !== 3) return notFound("Unknown Channel", 10003);
    if ((channel.owner ?? channel.recipients[0]?.id) !== ALICE) {
      return json({ message: "Missing Permissions", code: 50013 }, 403);
    }
    if (!user) return notFound("Unknown User", 10013);
    const index = channel.recipients.indexOf(user);
    if (index >= 0) {
      channel.recipients.splice(index, 1);
      dispatch("CHANNEL_RECIPIENT_REMOVE", { channel_id: m[1]!, user: wireUser(user) });
    }
    return new Response(null, { status: 204 });
  }

  if ((m = path.match(/^\/channels\/(\d+)\/messages\/pins\/(\d+)$/)) && (method === "PUT" || method === "DELETE")) {
    const message = byId.get(m[2]!);
    if (!message || message.channel !== m[1]) return notFound("Unknown Message", 10008);
    if (!privates.has(message.channel) && !aliceMay(51)) return json({ message: "Missing Permissions", code: 50013 }, 403);
    const list = pins.get(message.channel) ?? [];
    const others = list.filter((pin) => pin.message !== message);
    if (method === "PUT" && others.length === list.length) {
      pins.set(message.channel, [{ message, at: Date.now() }, ...others]);
      dispatch("MESSAGE_CREATE", dispatched(post(message.channel, users.alice, "", Date.now(), { type: 6, pinned: message.id }), origin));
    } else if (method === "DELETE") {
      pins.set(message.channel, others);
    }
    dispatch("MESSAGE_UPDATE", dispatched(message, origin));
    const latest = pins.get(message.channel)?.[0];
    dispatch("CHANNEL_PINS_UPDATE", {
      channel_id: message.channel,
      last_pin_timestamp: latest ? iso(latest.at) : null,
      ...guildOf(message.channel),
    });
    return empty();
  }

  if (method === "GET" && (m = path.match(/^\/channels\/(\d+)\/messages\/pins$/))) {
    if (!messages.has(m[1]!)) return notFound("Unknown Channel", 10003);
    const items = (pins.get(m[1]!) ?? []).map((pin) => ({ pinned_at: iso(pin.at), message: wireMessage(pin.message, origin) }));
    return json({ items, has_more: false });
  }

  if (method === "GET" && (m = path.match(/^\/channels\/(\d+)\/messages\/search$/))) {
    const list = messages.get(m[1]!);
    if (!list || !privates.has(m[1]!)) return notFound("Unknown Channel", 10003);
    searches.push(url.search.slice(1));
    if (!indexed.has(m[1]!)) {
      indexed.add(m[1]!);
      return stillIndexing();
    }
    return searchPage(url, list.filter(searchFilter(url)).reverse(), (message) => wireMessage(message, origin));
  }

  // Starting a thread from a message: a public one, or an announcement
  // thread in an announcement channel, with the message's id. Its first
  // message points back at the message, which gains it, and its channel
  // hears of it if the message wasn't among its ten newest.
  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/messages\/(\d+)\/threads$/))) {
    const parent = m[1]!;
    const id = m[2]!;
    if (!messages.has(parent) || privates.has(parent) || threads.has(parent)) return notFound("Unknown Channel", 10003);
    const original = byId.get(id);
    if (!original || original.channel !== parent) return notFound("Unknown Message", 10008);
    const body: any = await req.json();
    threadCreates.push({ channel: parent, message: id, ...body });
    const invalid = threadNameError(body.name);
    if (invalid) return invalid;
    if (threads.has(id)) return json({ message: "A thread has already been created for this message", code: 160004 }, 400);
    const now = Date.now();
    const thread = makeThread(id, body.name.trim(), users.alice, now, [ALICE], { parent, autoArchive: body.auto_archive_duration ?? 4320 });
    post(thread.id, users.alice, "", now, { type: 21, starter: id });
    announceThread(thread);
    dispatch("MESSAGE_UPDATE", dispatched(original, origin));
    if (!messages.get(parent)!.slice(-10).includes(original)) noticeThread(thread, origin);
    return json(wireThread(thread), 201);
  }

  // Posting in #ideas, as Discord's client does with use_nested_fields:
  // a title, at most five of its tags, the moderated one only for those
  // who manage threads (not Alice), one when the forum requires it, and a
  // first message of text, uploaded files or both, whose id is the post's.
  // THREAD_CREATE and THREAD_MEMBERS_UPDATE come, then the message; the
  // answer is the post with its message.
  if (method === "POST" && path === `/channels/${FORUM}/threads`) {
    const body: any = await req.json();
    threadCreates.push({ channel: FORUM, ...body });
    const invalid = threadNameError(body.name);
    if (invalid) return invalid;
    const tags: string[] = body.applied_tags ?? [];
    const known = FORUM_TAGS.filter((tag) => !tag.moderated).map((tag) => tag.id);
    if (tags.length > 5 || tags.some((tag) => !known.includes(tag))) {
      return json({ message: "Invalid Form Body", code: 50035, errors: { applied_tags: { _errors: [{ code: "INVALID_TAG", message: "Invalid tag" }] } } }, 400);
    }
    if (forumRequiresTag && tags.length === 0) {
      return json({ message: "A tag is required to create a forum post in this channel", code: 40067 }, 400);
    }
    const content = String(body.message?.content ?? "");
    if (!content.trim() && !body.message?.attachments?.length) {
      return json({ message: "Cannot send an empty message", code: 50006 }, 400);
    }
    const now = Date.now();
    const id = nextId(now);
    const files = takeUploads(body.message?.attachments, id);
    if (!files) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    const thread = makePost(body.name.trim(), users.alice, now, content, {
      tags, autoArchive: body.auto_archive_duration ?? 4320,
    }, id);
    const first = byId.get(thread.id)!;
    first.files.push(...files);
    announceThread(thread);
    dispatch("MESSAGE_CREATE", dispatched(first, origin));
    return json({ ...(wireThread(thread) as Record<string, unknown>), message: wireMessage(first, origin) }, 201);
  }

  // Starting a thread without a message: public or private in a text
  // channel, as `type` says. A public one's channel hears of it.
  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/threads$/))) {
    const parent = m[1]!;
    if (!messages.has(parent) || privates.has(parent) || threads.has(parent)) return notFound("Unknown Channel", 10003);
    const body: any = await req.json();
    threadCreates.push({ channel: parent, ...body });
    const invalid = threadNameError(body.name);
    if (invalid) return invalid;
    if (body.type !== 11 && body.type !== 12) {
      return json({ message: "Invalid Form Body", code: 50035, errors: { type: { _errors: [{ code: "BASE_TYPE_CHOICES", message: "Value must be one of {11, 12}." }] } } }, 400);
    }
    const now = Date.now();
    const thread = makeThread(nextId(now), body.name.trim(), users.alice, now, [ALICE], { parent, type: body.type, autoArchive: body.auto_archive_duration ?? 4320 });
    announceThread(thread);
    if (thread.type !== 12) noticeThread(thread, origin);
    return json(wireThread(thread), 201);
  }

  // A channel's threads that Alice may see, as Discord's client lists them:
  // `archived` picks a kind, `name` finds them by the words of their names,
  // the newest message first, `limit` from the `offset`th. The first search
  // of each channel answers 202, as Discord's does while it indexes it.
  if ((m = path.match(/^\/channels\/(\d+)\/thread-members\/@me\/settings$/)) && method === "PATCH") {
    const thread = threads.get(m[1]!);
    if (!thread?.members.has(ALICE)) return json({ message: "Missing Access", code: 50001 }, 403);
    const body = await req.json() as { flags?: number; muted?: boolean; mute_config?: unknown };
    const before = wireThreadMember(thread);
    thread.settings = {
      flags: body.flags === undefined ? before.flags : (body.flags & 14) | (before.flags & 1),
      muted: body.muted ?? before.muted,
      mute_config: body.mute_config !== undefined ? body.mute_config : before.mute_config,
    };
    const member = wireThreadMember(thread);
    dispatch("THREAD_MEMBER_UPDATE", { ...member, guild_id: GUILD });
    return json(member);
  }
  if ((m = path.match(/^\/channels\/(\d+)\/thread-members\/@me$/)) && ["POST", "PUT", "DELETE"].includes(method)) {
    const thread = threads.get(m[1]!);
    if (!thread || !visibleThread(thread)) return notFound("Unknown Channel", 10003);
    if (thread.archived) return json({ message: "Thread is archived", code: 50083 }, 400);
    threadMemberRequests.push(`${method} ${url.searchParams.get("location")}`);
    if (method === "DELETE") leaveThread(thread);
    else joinThread(thread);
    return empty();
  }
  if (method === "GET" && (m = path.match(/^\/channels\/(\d+)\/threads\/search$/))) {
    const parent = m[1]!;
    if (!messages.has(parent) || privates.has(parent) || threads.has(parent)) return notFound("Unknown Channel", 10003);
    threadSearches.push(url.search.slice(1));
    if (!indexed.has(`threads:${parent}`)) {
      indexed.add(`threads:${parent}`);
      return json({ message: "Index not yet available. Try again later", code: 110000, documents_indexed: 0, retry_after: 0 }, 202);
    }
    const archived = url.searchParams.get("archived");
    const words = (url.searchParams.get("name") ?? "").toLowerCase().split(/\s+/).filter(Boolean);
    // A forum's tags come joined by commas in one `tag`, as Discord's client
    // sends them, kept by some of them or all as `tag_setting` says.
    const tags = (url.searchParams.get("tag") ?? "").split(",").filter(Boolean);
    const matchAll = url.searchParams.get("tag_setting") === "match_all";
    const limit = Math.min(25, Math.max(1, Number(url.searchParams.get("limit") ?? 25)));
    const offset = Number(url.searchParams.get("offset") ?? 0);
    const found = [...threads.values()]
      .filter((thread) => thread.parent === parent && visibleThread(thread))
      .filter((thread) => archived === null || thread.archived === (archived === "true"))
      .filter((thread) => words.every((word) => thread.name.toLowerCase().includes(word)))
      .filter((thread) => {
        const has = (tag: string) => (thread.tags ?? []).includes(tag);
        return tags.length === 0 || (matchAll ? tags.every(has) : tags.some(has));
      })
      .sort((a, b) => (threadActivity(b) > threadActivity(a) ? 1 : -1));
    const page = found.slice(offset, offset + limit);
    return json({
      threads: page.map((thread) => {
        const { member: _member, ...wire } = wireThread(thread) as Record<string, unknown>;
        return wire;
      }),
      members: page.filter((thread) => thread.members.has(ALICE)).map(wireThreadMember),
      has_more: offset + limit < found.length,
      total_results: found.length,
      // A forum post's first message, which has its id.
      first_messages: page
        .map((thread) => messages.get(thread.id)!.find((message) => message.id === thread.id))
        .filter((message) => message !== undefined)
        .map((message) => ({ ...wireMessage(message, origin), guild_id: GUILD })),
      most_recent_messages: page
        .map((thread) => messages.get(thread.id)!.at(-1))
        .filter((message) => message !== undefined)
        .map((message) => ({ ...wireMessage(message, origin), guild_id: GUILD })),
    });
  }

  // A forum's posts' first and newest messages, and who started them, as
  // Discord's client asks for its cards: at most ten.
  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/post-data$/))) {
    const forum = m[1]!;
    if (forum !== FORUM) return notFound("Unknown Channel", 10003);
    const body = await req.json() as { thread_ids?: unknown };
    const ids = Array.isArray(body.thread_ids) ? body.thread_ids.filter((id): id is string => typeof id === "string") : [];
    if (!ids.length || ids.length > 10) {
      return json({ message: "Invalid Form Body", code: 50035, errors: { thread_ids: { _errors: [{ code: "BASE_TYPE_BAD_LENGTH", message: "Must be between 1 and 10 in length." }] } } }, 400);
    }
    postDataRequests.push(ids);
    const answer: Record<string, unknown> = {};
    for (const id of ids) {
      const thread = threads.get(id);
      if (!thread || thread.parent !== forum || !visibleThread(thread)) continue;
      const list = messages.get(id)!;
      const first = list.find((message) => message.id === id);
      const wire = (message: Message | undefined) => (message ? { ...wireMessage(message, origin), guild_id: GUILD } : null);
      answer[id] = { first_message: wire(first), most_recent_message: wire(list.at(-1)), owner: { ...member(thread.owner), guild_id: GUILD } };
    }
    return json({ threads: answer });
  }

  // A server's messages, in the channels `channel_id` names or in all of
  // them, found by their text; the first search of each server answers 202,
  // as Discord's does while it indexes it.
  if (method === "GET" && (m = path.match(/^\/guilds\/(\d+)\/messages\/search$/))) {
    const guild = m[1]!;
    const channels = [...messages.keys()].filter((id) => !privates.has(id) && guildOf(id).guild_id === guild);
    if (!channels.length) return notFound("Unknown Guild", 10004);
    const asked = url.searchParams.getAll("channel_id");
    if (asked.some((id) => !channels.includes(id))) return notFound("Unknown Channel", 10003);
    searches.push(url.search.slice(1));
    if (!indexed.has(guild)) {
      indexed.add(guild);
      return stillIndexing();
    }
    const found = (asked.length ? asked : channels)
      .flatMap((id) => messages.get(id)!)
      .filter((message) => message.type === 0 || message.type === 19)
      .filter(searchFilter(url))
      .sort((a, b) => (BigInt(b.id) > BigInt(a.id) ? 1 : -1));
    return searchPage(url, found, (message) => ({ ...wireMessage(message, origin), guild_id: guild }));
  }

  // Each message request's latest message, for the requests list: 1 to 25
  // channel_ids, repeated. A channel that isn't a request is left out.
  if (method === "GET" && path === "/users/@me/message-requests/supplemental-data") {
    const asked = url.searchParams.getAll("channel_ids");
    if (asked.length < 1 || asked.length > 25) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    return json(
      asked.flatMap((id) => {
        const last = privates.get(id)?.request ? messages.get(id)?.at(-1) : undefined;
        return last ? [{ channel_id: id, message_preview: wireMessage(last, origin) }] : [];
      }),
    );
  }

  // This account's recent mentions, as Discord's Mentions inbox lists them:
  // the newest first, up to 100, only before `before`, and in one server with
  // `guild_id`. A role counts for Alice when she has it, and @everyone and
  // @here when the author may use them, as `roles` and `everyone` say.
  if (method === "GET" && path === "/users/@me/mentions") {
    const limit = Number(url.searchParams.get("limit") ?? 25);
    if (!Number.isInteger(limit) || limit < 1 || limit > 100) {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    const before = url.searchParams.get("before");
    const beforeId = before && /^\d+$/.test(before) ? BigInt(before) : null;
    const inGuild = url.searchParams.get("guild_id");
    const withRoles = url.searchParams.get("roles") !== "false";
    const withEveryone = url.searchParams.get("everyone") !== "false";
    const herRoles = new Set(memberRoles.get(ALICE) ?? []);
    const found = [...byId.values()]
      .filter((message) => beforeId === null || BigInt(message.id) < beforeId)
      .filter((message) => !inGuild || guildOf(message.channel).guild_id === inGuild)
      .filter((message) => {
        if (message.author.id === ALICE) return false;
        // A reply that pings her names her in its metadata rather than its
        // text, as Discord's own inbox lists it: `reply` is the id of the
        // message it answers.
        if (message.reply && byId.get(message.reply)?.author.id === ALICE) return true;
        const named = [...message.content.matchAll(/<@!?(\d+)>/g)].map((match) => match[1]);
        if (named.includes(ALICE)) return true;
        // As Discord, only roles and @everyone that the author may mention count.
        if (message.author.id !== users.bob.id && !message.author.bot && !world) return false;
        if (withEveryone && /@(everyone|here)\b/.test(message.content)) return true;
        return withRoles
          && [...message.content.matchAll(/<@&(\d+)>/g)].some((match) => herRoles.has(match[1]!));
      })
      .sort((a, b) => (BigInt(b.id) > BigInt(a.id) ? 1 : -1))
      .slice(0, limit)
      .map((message) => ({ ...wireMessage(message, origin), ...guildOf(message.channel) }));
    return json(found);
  }

  // Accepting a message request makes it a DM; ignoring it closes the DM.
  if ((m = path.match(/^\/channels\/(\d+)\/recipients\/@me$/))) {
    const id = m[1]!;
    const channel = privates.get(id);
    if (!channel?.request) return notFound("Unknown Channel", 10003);
    if (method === "PUT") {
      const body: any = await req.json();
      if (body.consent_status !== 2) return json({ message: "Invalid Form Body", code: 50035 }, 400);
      channel.request = false;
      channel.spam = false;
      const wire = wirePrivate(id, channel, "objects");
      dispatch("CHANNEL_UPDATE", wire);
      return json(wire);
    }
    if (method === "DELETE") {
      privates.delete(id);
      const wire = { ...wirePrivate(id, channel, "objects"), is_message_request: false };
      const last = messages.get(id)!.at(-1)!.id;
      readStates.set(id, { last, mentions: 0 });
      dispatch("CHANNEL_UPDATE", wire);
      dispatch("MESSAGE_ACK", { channel_id: id, message_id: last, version: readStates.version, mention_count: 0 });
      dispatch("CHANNEL_DELETE", wire);
      return json(wire);
    }
  }

  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/typing$/))) {
    return messages.has(m[1]!) ? empty() : notFound("Unknown Channel", 10003);
  }

  return null;
}
