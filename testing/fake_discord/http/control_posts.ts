// Controls that make Bob post.
import { ALICE, BOTS, DM_BOB, DM_DAVE, GENERAL, WEEKEND } from "../base/config.ts";
import { users } from "../base/users.ts";
import { bit, snowflake } from "../base/ids.ts";
import { png } from "../base/images.ts";
import { addFile } from "../chat/files.ts";
import { messages, nextId, post, privates, wirePrivate, type Private } from "../chat/messages.ts";
import { makeThread, wireThread } from "../chat/threads.ts";
import { voice } from "../voice/voice_state.ts";
import { dispatch, generalTopic, setGeneralTopic } from "../gateway/gateway.ts";
import { channelEdits } from "../guild/channels.ts";
import { moved } from "../voice/rooms.ts";
import { joinCall, returnTo, ring } from "../voice/calls.ts";
import { postEmbeds, postShowcase, postSounds, postVideo, postVoiceMessage } from "../app/posts_embeds.ts";
import { postComponents, postForwardedCard } from "../app/posts_components.ts";
import { dispatched } from "../chat/wire_message.ts";
import { guildChannels } from "../guild/channel_list.ts";
import { guild } from "../guild/guild_wire.ts";
import { plans } from "../seed/threads.ts";

export async function postControls(req: Request, path: string, origin: string, url: URL): Promise<Response | null> {
  if (req.method === "POST" && path === "/_control/showcase") {
    postShowcase(origin);
    return new Response("showcase posted\n");
  }
  if (req.method === "POST" && path === "/_control/clip") {
    postVideo(origin, url.searchParams.get("channel") ?? GENERAL);
    return new Response("video posted\n");
  }
  if (req.method === "POST" && path === "/_control/sounds") {
    postSounds(origin, url.searchParams.get("channel") ?? GENERAL);
    return new Response("sounds posted\n");
  }
  if (req.method === "POST" && path === "/_control/voice-message") {
    postVoiceMessage(origin, url.searchParams.get("channel") ?? GENERAL);
    return new Response("voice message posted\n");
  }
  if (req.method === "POST" && path === "/_control/components") {
    return new Response(`${postComponents(origin)}\n`);
  }
  if (req.method === "POST" && path === "/_control/forwarded-card") {
    const from = url.searchParams.get("from") ?? WEEKEND;
    return new Response(`${postForwardedCard(origin, from, url.searchParams.get("channel") ?? GENERAL)}\n`);
  }
  if (req.method === "POST" && path === "/_control/webhook") {
    const speak = (username: string, avatar: string, text: string) => {
      const author = { id: "1400000000000000888", username, global_name: null, avatar, bot: true };
      const message = post(GENERAL, author, text, Date.now(), { webhook: true });
      dispatch("MESSAGE_CREATE", dispatched(message, origin));
      return message;
    };
    const first = speak("Robin", "robin", "Are we still meeting at the station?");
    speak("Sam", "sam", "Yes, at six.");
    speak("Sam", "sam", "I'll bring the tickets.");
    const reply = post(GENERAL, users.bob, "See you there!", Date.now(), { reply: first.id });
    dispatch("MESSAGE_CREATE", dispatched(reply, origin));
    return new Response(first.id);
  }
  if (req.method === "POST" && path === "/_control/unlooked-reply") {
    const channel = url.searchParams.get("channel") ?? GENERAL;
    const to = url.searchParams.get("to");
    if (!to) return new Response("to is required\n", { status: 400 });
    const message = post(channel, users.bob, "About that", Date.now(), { reply: to, unlooked: true });
    dispatch("MESSAGE_CREATE", dispatched(message, origin));
    return new Response(message.id);
  }
  if (req.method === "POST" && path === "/_control/embeds") {
    postEmbeds(origin, url.searchParams.get("channel") ?? GENERAL);
    return new Response("embeds posted\n");
  }
  if (req.method === "POST" && path === "/_control/gallery") {
    const now = Date.now();
    const shades: [string, number, number, number[]][] = [
      ["dawn.png", 1600, 1000, [240, 160, 90]],
      ["noon.png", 1000, 1600, [90, 170, 230]],
      ["dusk.png", 1200, 1200, [140, 90, 200]],
    ];
    const files = shades.map(([filename, width, height, [r, g, b]], index) => {
      const draw = (w: number, h: number) => png(w, h, (x, y) => [(r! * (w - x)) / w, (g! * (h - y)) / h, b!, 255].map(Math.round));
      return addFile({ id: snowflake(now, 10 + index), channel: GENERAL, filename, contentType: "image/png", data: draw(width, height), width, height, draw });
    });
    const message = post(GENERAL, users.bob, "Three from today", now, { files });
    dispatch("MESSAGE_CREATE", dispatched(message, origin));
    return new Response("gallery posted\n");
  }
  if (req.method === "POST" && path === "/_control/dm") {
    if (!privates.has(DM_DAVE)) {
      const channel: Private = { type: 1, recipients: [users.dave] };
      privates.set(DM_DAVE, channel);
      messages.set(DM_DAVE, []);
      dispatch("CHANNEL_CREATE", wirePrivate(DM_DAVE, channel, "objects"));
    }
    const message = post(DM_DAVE, users.dave, `Hi Alice, it's Dave (${messages.get(DM_DAVE)!.length + 1})`, Date.now());
    dispatch("MESSAGE_CREATE", dispatched(message, origin));
    return new Response("Dave wrote\n");
  }
  if (req.method === "POST" && path === "/_control/call") {
    const channel = url.searchParams.has("group") ? WEEKEND : DM_BOB;
    joinCall(users.bob.id, channel, origin);
    const others = privates.get(channel)!.recipients.map((user) => user.id).filter((user) => user !== users.bob.id);
    ring(channel, [ALICE, ...others], origin);
    return new Response("Bob is calling\n");
  }
  if (req.method === "POST" && path === "/_control/hang-up") {
    for (const [user, state] of [...voice]) {
      if (user === ALICE || state.guild) continue;
      const back = returnTo.get(user);
      returnTo.delete(user);
      if (back) voice.set(user, back);
      else voice.delete(user);
      moved(user, state, origin);
    }
    return new Response("everyone hung up\n");
  }
  if (req.method === "POST" && path === "/_control/hide-from-bots") {
    // The channel in the body is hidden from the Bots role, which gives it
    // a member list of its own; an empty body shows it again.
    const id = await req.text();
    const hidden = { id: BOTS, type: 0, allow: "0", deny: String(bit(10)) };
    for (const channel of guildChannels()) {
      const overwrites = channel.id === id ? [hidden] : [];
      if (JSON.stringify(channel.permission_overwrites) === JSON.stringify(overwrites)) continue;
      channelEdits.set(channel.id, { ...channelEdits.get(channel.id), permission_overwrites: overwrites });
      dispatch("CHANNEL_UPDATE", { ...channel, permission_overwrites: overwrites });
    }
    return new Response("hidden from Bots\n");
  }
  if (req.method === "POST" && path === "/_control/topic") {
    setGeneralTopic((await req.text()) || null);
    dispatch("CHANNEL_UPDATE", guild().channels.find((channel) => channel.id === GENERAL));
    return new Response("#general's topic changed\n");
  }
  if (req.method === "POST" && path === "/_control/thread-reply") {
    const message = post(plans.id, users.carol, "Bringing the map", Date.now());
    dispatch("MESSAGE_CREATE", dispatched(message, url.origin));
    return Response.json(message.id);
  }
  if (req.method === "POST" && path === "/_control/thread-start") {
    const now = Date.now();
    const thread = makeThread(nextId(now), "Movie night", users.bob, now, [users.bob.id]);
    dispatch("THREAD_CREATE", { ...wireThread(thread), newly_created: true });
    const notice = post(GENERAL, users.bob, thread.name, now, { type: 18, notice: thread.id });
    dispatch("MESSAGE_CREATE", dispatched(notice, url.origin));
    const first = post(thread.id, users.bob, "Friday at 8?", now);
    dispatch("MESSAGE_CREATE", dispatched(first, url.origin));
    return Response.json(thread.id);
  }

  return null;
}
