// Controls for load: busy servers, crowds, speakers and bursts.
import { GENERAL } from "../base/config.ts";
import { users, type User } from "../base/users.ts";
import { snowflake } from "../base/ids.ts";
import { png } from "../base/images.ts";
import { json } from "../base/http.ts";
import { addFile, wireAttachment } from "../chat/files.ts";
import { post } from "../chat/messages.ts";
import {
  burst,
  burstPictures,
  burstPosted,
  burstTotal,
  crowd,
  crowdCount,
  setBurst,
  setBurstPictures,
  setBurstPosted,
  setBurstTotal,
  setCrowd,
  setCrowdCount,
} from "../chat/history_inputs.ts";
import { voice } from "../voice/voice_state.ts";
import { dispatch } from "../gateway/gateway.ts";
import { memberLook } from "../guild/member_looks.ts";
import { voiceSockets } from "../voice/voice_types.ts";
import { speakersStart, speakerTimers } from "../voice/speakers.ts";
import { announce } from "../voice/rooms.ts";
import { busy, busyCount, chat, setBusy, setBusyCount, setChat } from "./diagnostics.ts";
import { dispatched } from "../chat/wire_message.ts";
import { feedFetches } from "../guild/member_list.ts";
import { burstAuthors, rooms } from "../seed/history.ts";
import { fillerList } from "../seed/fillers.ts";

export async function loadControls(req: Request, path: string, origin: string, url: URL): Promise<Response | null> {
  if (req.method === "POST" && path === "/_control/busy-start") {
    if (fillerList.length === 0) return new Response("no filler servers; start with --servers N\n", { status: 400 });
    clearInterval(busy);
    setBusy(setInterval(() => {
      const channel = fillerList[(busyCount * 7919) % fillerList.length]!;
      setBusyCount(busyCount + 1);
      dispatch("MESSAGE_CREATE", dispatched(post(channel, users.bob, `Busy ${busyCount}`, Date.now()), origin));
    }, 100));
    return new Response("busy started\n");
  }
  if (req.method === "POST" && path === "/_control/busy-stop") {
    clearInterval(busy);
    setBusy(undefined);
    return new Response("busy stopped\n");
  }
  if (req.method === "POST" && path === "/_control/crowd-start") {
    clearInterval(crowd);
    setCrowd(setInterval(() => {
      const n = (setCrowdCount(crowdCount + 1) - 1);
      const person: User = {
        id: (1_800_000_000_000_000_000n + BigInt(n)).toString(),
        username: `crowd${n}`,
        global_name: `Crowd ${n}`,
        avatar: `c${n}`,
        ...memberLook(n),
      };
      const message = post(rooms.at(-1) ?? GENERAL, person, `Hello from ${person.global_name}`, Date.now());
      dispatch("MESSAGE_CREATE", dispatched(message, origin));
    }, 20));
    return new Response("crowd started\n");
  }
  if (req.method === "POST" && path === "/_control/speakers-start") {
    const calls = [...voiceSockets].filter((ws) => !ws.data.stream && ws.data.callKey);
    // Carol and Dave sit muted in the Lounge; they unmute to speak.
    for (const user of [users.carol.id, users.dave.id]) {
      const state = voice.get(user);
      if (state?.self_mute) {
        voice.set(user, { ...state, self_mute: false, self_deaf: false });
        announce(user);
      }
    }
    const spoke = calls.filter((ws) => speakersStart(ws)).length;
    return new Response(`three speak in ${spoke} call(s)\n`, { status: spoke ? 200 : 409 });
  }
  if (req.method === "POST" && path === "/_control/speakers-stop") {
    for (const timer of speakerTimers.splice(0)) clearInterval(timer);
    return new Response("speakers stopped\n");
  }
  if (req.method === "GET" && path === "/_control/burst") {
    return Response.json({ posted: burstPosted, total: burstTotal, done: burst === undefined });
  }
  if (req.method === "POST" && path === "/_control/burst") {
    clearInterval(burst);
    burstPictures ?? setBurstPictures(Array.from({ length: 6 }, (_, k) =>
      png(960, 640, (x, y) => [(k * 40 + Math.floor(x / 4)) & 255, (k * 70 + Math.floor(y / 3)) & 255, (x ^ y) & 255, 255])));
    const pictures = burstPictures;
    setBurstTotal(Number(url.searchParams.get("count") ?? 1000));
    setBurstPosted(0);
    const elsewhere = [...rooms, ...fillerList];
    let general = 0;
    const picture = (channel: string, id: string, n: number) =>
      addFile({ id, channel, filename: `burst${n}.png`, contentType: "image/png", data: pictures[n % pictures.length]!, width: 960, height: 640 });
    setBurst(setInterval(() => {
      for (let tick = 0; tick < 150 && burstPosted < burstTotal; tick++) {
        const n = (setBurstPosted(burstPosted + 1) - 1);
        const now = Date.now();
        const author = burstAuthors[n % burstAuthors.length]!;
        if (n % 3 === 0 || elsewhere.length === 0) {
          const g = general++;
          const files = g % 4 === 0 ? [picture(GENERAL, snowflake(now, 200 + tick), n)] : [];
          const shown = g % 5 === 0 ? picture(GENERAL, snowflake(now, 400 + tick), n + 1) : undefined;
          const embeds = shown
            ? (origin: string) => [{
              type: "rich", title: `Burst article ${n}`, description: "A link someone posted, with its picture.",
              color: 0x5865f2, image: { ...wireAttachment(shown, origin), url: `${origin}/attachments/${GENERAL}/${shown.id}/${shown.filename}` },
            }]
            : undefined;
          const message = post(GENERAL, author, `Burst ${n}: a message with a few words in it`, now, { files, ...(embeds ? { embeds } : {}) });
          dispatch("MESSAGE_CREATE", dispatched(message, origin));
        } else {
          const channel = elsewhere[n % elsewhere.length]!;
          dispatch("MESSAGE_CREATE", dispatched(post(channel, author, `Burst ${n} elsewhere`, now), origin));
        }
      }
      if (burstPosted >= burstTotal) {
        clearInterval(burst);
        setBurst(undefined);
      }
    }, 10));
    return new Response(`burst of ${burstTotal} started\n`);
  }
  if (req.method === "POST" && path === "/_control/crowd-stop") {
    clearInterval(crowd);
    setCrowd(undefined);
    return new Response(`crowd stopped after ${crowdCount}\n`);
  }
  if (req.method === "POST" && path === "/_control/activity-stale") {
    dispatch("CONTENT_INVENTORY_INBOX_STALE", { refresh_after_ms: 0 });
    return new Response("activity feed stale\n");
  }
  if (req.method === "GET" && path === "/_control/activity-fetches") return json(feedFetches);
  if (req.method === "POST" && path === "/_control/chat-stop") {
    clearInterval(chat);
    setChat(undefined);
    return new Response("chat stopped\n");
  }

  return null;
}
