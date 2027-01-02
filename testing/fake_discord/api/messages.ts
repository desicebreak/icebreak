// Messages, reactions and polls.
import { ALICE } from "../base/config.ts";
import { userById, users } from "../base/users.ts";
import { wireUser } from "../base/looks.ts";
import { empty, json, notFound } from "../base/http.ts";
import { byId, guildOf, messages, post, privates, type Poll } from "../chat/messages.ts";
import { joinThread, takeUploads, threads, wireThread } from "../chat/threads.ts";
import { polls, pollVotes, reactorPages, reactorRemovals } from "../chat/request_logs.ts";
import { dispatch } from "../gateway/gateway.ts";
import { aliceMay } from "../guild/permissions.ts";
import { isAnimatedEmoji, stickerById } from "../guild/expressions.ts";
import { envFavorites, gifCatalog, linkedGifEmbed, wireGif } from "../app/gifs.ts";
import { memberIn } from "../app/env.ts";
import { forwardMisses, forwards, historyRequests } from "../http/diagnostics.ts";
import { dispatched, endPoll, previewUpdate, wireMessage } from "../chat/wire_message.ts";
import { readStates } from "../seed/read_state.ts";

export async function messageRoutes(req: Request, path: string, origin: string, url: URL, method: string, login: string | null, where: () => string | undefined): Promise<Response | null> {
  let m: RegExpMatchArray | null;

  if ((m = path.match(/^\/channels\/(\d+)\/messages$/))) {
    const list = messages.get(m[1]!);
    if (!list) return notFound("Unknown Channel", 10003);
    if (method === "GET") {
      const limit = Math.min(100, Math.max(1, Number(url.searchParams.get("limit") ?? 50)));
      const before = url.searchParams.get("before");
      const after = url.searchParams.get("after");
      const around = url.searchParams.get("around");
      let page = list;
      if (around) {
        // Half before the snowflake and half from it on, whether or not a
        // message has it.
        const older = list.filter((message) => BigInt(message.id) < BigInt(around));
        const newer = list.filter((message) => BigInt(message.id) >= BigInt(around));
        page = [...older.slice(-Math.floor(limit / 2)), ...newer.slice(0, Math.ceil(limit / 2))];
      }
      if (before) page = page.filter((message) => BigInt(message.id) < BigInt(before));
      if (after) page = page.filter((message) => BigInt(message.id) > BigInt(after)).slice(0, limit);
      page = page.slice(-limit).reverse();
      historyRequests.push(url.search);
      return json(page.map((message) => wireMessage(message, origin)));
    }
    if (method === "POST") {
      const body: any = await req.json();
      if (!privates.has(m[1]!) && !aliceMay(11)) return json({ message: "Missing Permissions", code: 50013 }, 403);
      const thread = threads.get(m[1]!);
      if (thread?.locked) return json({ message: "Thread is locked", code: 50083 }, 400);
      if (thread) {
        joinThread(thread);
        // Writing opens an archived thread again.
        if (thread.archived) {
          thread.archived = false;
          thread.archiveChanged = Date.now();
          dispatch("THREAD_UPDATE", wireThread(thread));
        }
      }
      // A forward carries a copy of the original, and nothing of its own.
      if (body.message_reference?.type === 1) {
        const ref = body.message_reference;
        if (body.content || body.attachments?.length) {
          return json({ message: "Forward messages cannot have additional content", code: 160011 }, 400);
        }
        const original = byId.get(ref.message_id);
        if (!original || original.channel !== ref.channel_id) return notFound("Unknown Message", 10008);
        if (forwardMisses.left > 0) {
          forwardMisses.left--;
          return notFound("Unknown Message", 10008);
        }
        forwards.push({ target: m[1]!, context: req.headers.get("X-Context-Properties") ?? "" });
        const forward = post(m[1]!, users.alice, "", Date.now(), {
          nonce: body.nonce ? String(body.nonce) : undefined,
          forward: original.id,
        });
        readStates.set(m[1]!, { last: forward.id, mentions: 0 });
        dispatch("MESSAGE_CREATE", dispatched(forward, origin));
        return json(wireMessage(forward, origin));
      }
      // A poll, as Discord takes it: a question, one to ten answers, and
      // how many hours it takes votes, up to 32 days'.
      let poll: Poll | undefined;
      if (body.poll) {
        const asked = body.poll;
        const answers: any[] = asked.answers ?? [];
        const question = asked.question?.text ?? "";
        const hours = Number(asked.duration ?? 24);
        if (!question || question.length > 300 || answers.length < 1 || answers.length > 10
            || answers.some((answer) => !answer.poll_media?.text || answer.poll_media.text.length > 55)
            || !(hours >= 1 && hours <= 768) || body.content) {
          return json({ message: "Invalid Form Body", code: 50035 }, 400);
        }
        poll = {
          question,
          answers: answers.map((answer, index) => ({
            id: index + 1,
            text: answer.poll_media.text,
            ...(answer.poll_media.emoji ? { emoji: { id: answer.poll_media.emoji.id ?? null, name: answer.poll_media.emoji.name ?? "" } } : {}),
          })),
          expiry: Date.now() + hours * 3_600_000,
          multiselect: !!asked.allow_multiselect,
          votes: new Map(),
          finalized: false,
        };
        polls.push(asked);
      }
      // A sticker, as Discord's client sends one: a message of the stickers
      // alone, one to three of them.
      let stickers: { id: string; name: string; format_type: number }[] | undefined;
      if (body.sticker_ids) {
        const ids: string[] = Array.isArray(body.sticker_ids) ? body.sticker_ids.map(String) : [];
        if (ids.length < 1 || ids.length > 3 || body.content) {
          return json({ message: "Invalid Form Body", code: 50035 }, 400);
        }
        stickers = [];
        for (const id of ids) {
          const sticker = stickerById(id);
          if (!sticker) return notFound("Unknown Sticker", 10060);
          stickers.push(sticker);
        }
      }
      const reply = body.message_reference?.message_id;
      const attached = takeUploads(body.attachments, m[1]!);
      if (!attached) return json({ message: "Invalid Form Body", code: 50035 }, 400);
      const message = post(m[1]!, users.alice, body.content ?? "", Date.now(), {
        nonce: body.nonce ? String(body.nonce) : undefined,
        reply: reply && byId.has(reply) ? reply : undefined,
        files: attached,
        stickers,
        poll,
      });
      // An env's favourite GIF comes with its embed, so a recording doesn't
      // show its link for the moment before the embed would come.
      const favorite = envFavorites?.findIndex((gif) => gif.url === message.content.trim()) ?? -1;
      if (favorite >= 0) {
        const gif = envFavorites![favorite]!;
        message.embeds = () => [{
          type: "gifv", url: gif.url, provider: { name: "Tenor", url: "https://tenor.co" },
          thumbnail: {
            url: gif.url, proxy_url: `${origin}/_favorites/${favorite}.${gif.extension}`,
            width: gif.media.width, height: gif.media.height, content_type: gif.media.contentType,
          },
        }];
      }
      readStates.set(m[1]!, { last: message.id, mentions: 0 });
      dispatch("MESSAGE_CREATE", dispatched(message, origin));
      // A GIF the picker sent gets its embed a moment later, as Discord's
      // embeds come: the provider's picture, without a video here.
      const sentGif = gifCatalog.find((gif) => wireGif(gif, origin).url === message.content.trim());
      const linked = linkedGifEmbed(message.content, origin);
      if (linked) {
        setTimeout(() => {
          message.embeds = () => [linked];
          dispatch("MESSAGE_UPDATE", previewUpdate(message, origin));
        }, 300);
      } else if (sentGif) {
        setTimeout(() => {
          const wired = wireGif(sentGif, origin);
          message.embeds = () => [{
            type: "gifv", url: wired.url, provider: { name: "Klipy", url: "https://klipy.com" },
            thumbnail: { url: `https://static.klipy.com/${sentGif.name}.webp`, proxy_url: wired.src, width: sentGif.width, height: sentGif.height, content_type: "image/webp" },
          }];
          dispatch("MESSAGE_UPDATE", previewUpdate(message, origin));
        }, 300);
      }
      return json(wireMessage(message, origin));
    }
  }

  if ((m = path.match(/^\/channels\/(\d+)\/messages\/(\d+)$/))) {
    const message = byId.get(m[2]!);
    if (!message || message.channel !== m[1]) return notFound("Unknown Message", 10008);
    // Calls' notices and threads' first messages stay; others' messages
    // go only for those who may manage messages, never in a DM.
    if (method === "DELETE" && (message.type === 3 || message.type === 21)) {
      return json({ message: "Cannot execute action on a system message", code: 50021 }, 400);
    }
    if (method === "PATCH") {
      const body: any = await req.json();
      const flagsOnly = body.content === undefined && typeof body.flags === "number";
      const maySuppress = flagsOnly && !privates.has(message.channel) && aliceMay(13);
      if (message.author.id !== ALICE && !maySuppress) {
        return json({ message: "Cannot edit a message authored by another user", code: 50005 }, 403);
      }
      if (body.content !== undefined) {
        message.content = body.content;
        message.edited = Date.now();
      }
      if (typeof body.flags === "number") {
        message.flags = body.flags;
        if ((body.flags & 4) !== 0) message.embeds = undefined;
      }
      dispatch("MESSAGE_UPDATE", dispatched(message, origin));
      return json(wireMessage(message, origin));
    }
    if (method === "DELETE") {
      const others = !privates.has(message.channel) && aliceMay(13);
      if (message.author.id !== ALICE && !others) {
        return json({ message: "Missing Permissions", code: 50013 }, 403);
      }
      const list = messages.get(message.channel)!;
      list.splice(list.indexOf(message), 1);
      byId.delete(message.id);
      dispatch("MESSAGE_DELETE", { id: message.id, channel_id: message.channel, ...guildOf(message.channel) });
      return empty();
    }
  }

  // A moderator removing someone's reaction: /{emoji}/{type}/{user}.
  if (method === "DELETE" && (m = path.match(/^\/channels\/(\d+)\/messages\/(\d+)\/reactions\/([^/]+)\/[01]\/(\d+)$/))) {
    const message = byId.get(m[2]!);
    if (!message || message.channel !== m[1]) return notFound("Unknown Message", 10008);
    const [name, id = null] = decodeURIComponent(m[3]!).split(":");
    const reaction = message.reactions.find((r) => r.name === name && r.id === id);
    const user = m[4]!;
    if (!reaction?.users.delete(user)) return empty();
    if (reaction.users.size === 0) message.reactions.splice(message.reactions.indexOf(reaction), 1);
    reactorRemovals.push(`${message.id} ${name} ${user}`);
    dispatch("MESSAGE_REACTION_REMOVE", {
      user_id: user, channel_id: message.channel, message_id: message.id, ...guildOf(message.channel),
      emoji: { id, name }, burst: false, type: 0,
    });
    return empty();
  }

  // Who reacted with an emoji, as Discord pages them: by user id, from
  // after ?after, up to ?limit (25 unless it says, 100 at most). Burst
  // reactions (?type=1) are none here.
  if (method === "GET" && (m = path.match(/^\/channels\/(\d+)\/messages\/(\d+)\/reactions\/([^/]+)$/))) {
    const message = byId.get(m[2]!);
    if (!message || message.channel !== m[1]) return notFound("Unknown Message", 10008);
    const [name, id = null] = decodeURIComponent(m[3]!).split(":");
    const reaction = message.reactions.find((r) => r.name === name && r.id === id);
    if (!reaction) return notFound("Unknown Emoji", 10014);
    reactorPages.push(`${m[2]} ${decodeURIComponent(m[3]!)} ${url.search}`);
    if (url.searchParams.get("type") === "1") return json([]);
    const limit = Math.min(100, Math.max(1, Number(url.searchParams.get("limit") ?? 25)));
    const after = BigInt(url.searchParams.get("after") ?? 0);
    const page = [...reaction.users]
      .map((user) => userById.get(user)!)
      .filter((user) => BigInt(user.id) > after)
      .sort((a, b) => (BigInt(a.id) < BigInt(b.id) ? -1 : 1))
      .slice(0, limit);
    return json(page.map(wireUser));
  }

  if ((m = path.match(/^\/channels\/(\d+)\/messages\/(\d+)\/reactions\/([^/]+)\/@me$/))) {
    const message = byId.get(m[2]!);
    if (!message || message.channel !== m[1]) return notFound("Unknown Message", 10008);
    const [name, id = null] = decodeURIComponent(m[3]!).split(":");
    let reaction = message.reactions.find((r) => r.name === name && r.id === id);
    const add = method === "PUT";
    if (!add && method !== "DELETE") return notFound();
    if (add && !reaction) message.reactions.push((reaction = { name: name!, id, users: new Set() }));
    if (!reaction || reaction.users.has(ALICE) === add) return empty();
    if (add) reaction.users.add(ALICE);
    else reaction.users.delete(ALICE);
    if (reaction.users.size === 0) message.reactions.splice(message.reactions.indexOf(reaction), 1);
    dispatch(add ? "MESSAGE_REACTION_ADD" : "MESSAGE_REACTION_REMOVE", {
      user_id: ALICE,
      channel_id: message.channel,
      message_id: message.id,
      ...guildOf(message.channel),
      emoji: { id, name, ...(isAnimatedEmoji(id) ? { animated: true } : {}) },
      burst: false,
      type: 0,
      ...(add && !privates.has(message.channel) ? { member: memberIn(guildOf(message.channel).guild_id, users.alice) } : {}),
      ...(add ? { message_author_id: message.author.id } : {}),
    });
    return empty();
  }

  // Alice's vote, in place of her earlier one; none takes it back.
  if (method === "PUT" && (m = path.match(/^\/channels\/(\d+)\/polls\/(\d+)\/answers\/@me$/))) {
    const message = byId.get(m[2]!);
    if (!message || message.channel !== m[1]) return notFound("Unknown Message", 10008);
    const poll = message.poll;
    if (!poll) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    if (poll.finalized || poll.expiry <= Date.now()) return json({ message: "Poll voting blocked", code: 520000 }, 400);
    const body: any = await req.json();
    const chosen: number[] = (body.answer_ids ?? []).map(Number);
    if (!Array.isArray(body.answer_ids) || (chosen.length > 1 && !poll.multiselect)
        || chosen.some((id) => !poll.answers.some((answer) => answer.id === id))) {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    for (const answer of poll.answers) {
      const voters = poll.votes.get(answer.id) ?? new Set<string>();
      poll.votes.set(answer.id, voters);
      const add = chosen.includes(answer.id);
      if (voters.has(ALICE) === add) continue;
      if (add) voters.add(ALICE);
      else voters.delete(ALICE);
      dispatch(add ? "MESSAGE_POLL_VOTE_ADD" : "MESSAGE_POLL_VOTE_REMOVE", {
        user_id: ALICE,
        channel_id: message.channel,
        message_id: message.id,
        ...guildOf(message.channel),
        answer_id: answer.id,
      });
    }
    pollVotes.push(`${message.id} ${chosen.join(",")}`);
    return empty();
  }

  if (method === "POST" && (m = path.match(/^\/channels\/(\d+)\/polls\/(\d+)\/expire$/))) {
    const message = byId.get(m[2]!);
    if (!message || message.channel !== m[1] || !message.poll) return notFound("Unknown Message", 10008);
    if (message.author.id !== ALICE) return json({ message: "Missing Permissions", code: 50013 }, 403);
    if (!message.poll.finalized) endPoll(message, origin);
    return json(wireMessage(message, origin));
  }

  // Who voted for an answer, as Discord pages them: by user id, from after
  // ?after, up to ?limit (25 unless it says, 100 at most).
  if (method === "GET" && (m = path.match(/^\/channels\/(\d+)\/polls\/(\d+)\/answers\/(\d+)$/))) {
    const message = byId.get(m[2]!);
    if (!message || message.channel !== m[1] || !message.poll) return notFound("Unknown Message", 10008);
    const limit = Math.min(100, Math.max(1, Number(url.searchParams.get("limit") ?? 25)));
    const after = BigInt(url.searchParams.get("after") ?? 0);
    const users = [...(message.poll.votes.get(Number(m[3])) ?? [])]
      .map((user) => userById.get(user)!)
      .filter((user) => BigInt(user.id) > after)
      .sort((a, b) => (BigInt(a.id) < BigInt(b.id) ? -1 : 1))
      .slice(0, limit);
    return json({ users: users.map(wireUser) });
  }

  return null;
}
