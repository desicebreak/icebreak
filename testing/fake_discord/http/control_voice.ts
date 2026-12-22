// Controls for calls, cameras, the soundboard and streams.
import { ALICE, GUILD, LEADS_ROOM, LOUNGE } from "../base/config.ts";
import { users } from "../base/users.ts";
import { snowflake } from "../base/ids.ts";
import { json } from "../base/http.ts";
import { voiceChanges } from "../chat/members.ts";
import {
  channelInfoRequests,
  OTHER_CLIENT,
  startingVoice,
  streamKey,
  streams,
  syncVoiceStarted,
  voice,
  wireStream,
} from "../voice/voice_state.ts";
import { dispatch, send, sockets } from "../gateway/gateway.ts";
import { logouts } from "../gateway/remote_auth.ts";
import {
  callAudio,
  discovery,
  discoveryOff,
  MOVED_VOICE_TOKEN,
  received,
  setDiscoveryOff,
  setVoiceToken,
  streamRecovery,
  voiceEndpoint,
  voiceIdentifies,
  voiceLink,
  voicePrimes,
  voiceRecovery,
  voiceSockets,
  voiceToken,
} from "../voice/voice_types.ts";
import {
  customCallSounds,
  DEFAULT_SOUNDS,
  playSound,
  serverSounds,
  SOUND_APPLAUSE,
  soundboardSends,
  type SoundboardSound,
} from "../voice/soundboard.ts";
import { bobSpeaks } from "../voice/speakers.ts";
import {
  callCameras,
  callChannel,
  callCodecs,
  callWants,
  cameraRepairs,
  cameraWatchers,
  filmers,
  forcedCamera,
  offerCamera,
  withdrawCamera,
} from "../voice/cameras.ts";
import { chooseStreamCodec } from "../voice/rtp.ts";
import { announce, leadsRoomMade, moved, setLeadsRoomMade } from "../voice/rooms.ts";
import { endStream, streamServer } from "../gateway/client_messages.ts";
import { guildChannels } from "../guild/channel_list.ts";

export async function voiceControls(req: Request, path: string, origin: string, url: URL): Promise<Response | null> {
  if (path === "/_control/logouts") return Response.json(logouts);
  if (path === "/_control/voice-identifies") return Response.json(voiceIdentifies);
  if (path === "/_control/voice-primes") return Response.json(voicePrimes);
  if (path === "/_control/voice-changes") return Response.json(voiceChanges);
  // Who is in which voice channel, and whether muted or deafened.
  if (path === "/_control/voice-states") return Response.json(Object.fromEntries(voice));
  if (path === "/_control/channel-info") return Response.json(channelInfoRequests);
  if (req.method === "POST" && path === "/_control/hidden-voice") {
    if (!leadsRoomMade) {
      setLeadsRoomMade(true);
      dispatch("CHANNEL_CREATE", guildChannels().find((made) => made.id === LEADS_ROOM));
    }
    for (const user of [users.carol.id, users.dave.id]) {
      const before = voice.get(user);
      if (!before) continue;
      voice.set(user, { ...before, guild: GUILD, channel: LEADS_ROOM });
      moved(user, before, origin);
    }
    syncVoiceStarted();
    return new Response("Carol and Dave are in the Leads' hidden voice channel\n");
  }
  if (req.method === "POST" && path === "/_control/voice-reset") {
    // Bob, Carol and Dave back in the Lounge as they started, after a
    // test moved or disconnected them.
    for (const [user, state] of startingVoice()) {
      if (user === users.bob.id) continue;
      const before = voice.get(user);
      voice.set(user, state);
      moved(user, before, origin);
    }
    return new Response("Carol and Dave are back in the Lounge\n");
  }
  if (path === "/_control/call-audio") return Response.json(Object.fromEntries(callAudio));
  if (path === "/_control/call-video") {
    return json({
      decodes: Object.fromEntries([...callCodecs].map(([ssrc, { decodes }]) => [ssrc, decodes])),
      cameras: [...callCameras.values()].map(({ key: _, ...camera }) => camera),
      wants: Object.fromEntries(callWants),
      watchers: [...cameraWatchers.values()].map(({ timer: _, resend: _resend, repairs: _repairs, ...watcher }) => watcher),
      repairs: cameraRepairs,
    });
  }
  if (req.method === "POST" && path === "/_control/camera") {
    const query = new URL(req.url).searchParams;
    const name = query.get("who") ?? "bob";
    const filmer = filmers[name];
    const state = filmer && voice.get(filmer.user);
    if (!filmer || !state) return new Response(`${name} isn't in a call\n`, { status: 409 });
    // ?codec=vp8 sends every camera in that codec from now on, whatever a
    // viewer decodes, as a sender that insists on it; ?codec= ends that.
    if (query.has("codec")) forcedCamera.codec = query.get("codec") || undefined;
    state.self_video = !query.has("off");
    announce(filmer.user);
    const calls = [...voiceSockets].filter((ws) => !ws.data.stream && ws.data.callKey && callChannel(ws) === state.channel);
    for (const ws of calls) {
      if (state.self_video) offerCamera(ws, name, true);
      else withdrawCamera(ws, name);
    }
    return new Response(`${name}'s camera is ${state.self_video ? "on" : "off"} in ${calls.length} call(s)\n`);
  }
  if (path === "/_control/soundboard-sends") return Response.json(soundboardSends);
  if (path === "/_control/custom-call-sounds") return Response.json(customCallSounds);
  if (req.method === "POST" && path === "/_control/soundboard-play") {
    const who = url.searchParams.get("user") ?? "bob";
    const user = Object.values(users).find((found) => found.username === who);
    const id = url.searchParams.get("sound") ?? SOUND_APPLAUSE;
    const sound = [...DEFAULT_SOUNDS, ...serverSounds].find((found) => found.sound_id === id);
    if (!user || !sound) return new Response("no such person or sound\n", { status: 400 });
    return playSound(user.id, sound)
      ? new Response(`${user.username} played ${sound.name}\n`)
      : new Response(`${user.username} isn't in voice\n`, { status: 409 });
  }
  if (req.method === "POST" && path === "/_control/soundboard-add") {
    const added: SoundboardSound = {
      sound_id: snowflake(Date.now(), serverSounds.length), name: url.searchParams.get("name") ?? "New sound",
      volume: 1, emoji_id: null, emoji_name: "🔔", guild_id: GUILD, user_id: users.bob.id, available: true,
    };
    serverSounds.push(added);
    dispatch("GUILD_SOUNDBOARD_SOUND_CREATE", added);
    return new Response(`${added.sound_id}\n`);
  }
  if (req.method === "POST" && path === "/_control/bob-speak") {
    const calls = [...voiceSockets].filter((ws) => !ws.data.stream && ws.data.callKey);
    const spoke = calls.filter((ws) => bobSpeaks(ws)).length;
    return new Response(`Bob speaks in ${spoke} call(s)\n`, { status: spoke ? 200 : 409 });
  }
  if (req.method === "POST" && path === "/_control/voice-clients") {
    // Someone the gateway hasn't reported connects to Alice's calls, as
    // the voice server says with op 11, or with ?left leaves, op 13.
    const user = url.searchParams.get("user") ?? "";
    const left = url.searchParams.has("left");
    const calls = [...voiceSockets].filter((ws) => !ws.data.stream && ws.data.callKey);
    for (const ws of calls) {
      ws.send(JSON.stringify(left ? { op: 13, d: { user_id: user } } : { op: 11, d: { user_ids: [user] } }));
    }
    return new Response(`told ${calls.length} call(s)\n`, { status: calls.length ? 200 : 409 });
  }
  if (req.method === "POST" && path === "/_control/voice-link") {
    voiceLink.ping = Number(url.searchParams.get("ping") ?? 0);
    voiceLink.loss = Number(url.searchParams.get("loss") ?? 0);
    return new Response(`heartbeat ACKs ${voiceLink.ping} ms late, ${voiceLink.loss}% of call audio lost\n`);
  }
  if (req.method === "POST" && path === "/_control/discovery-drop") {
    discovery.drop = Number(url.searchParams.get("count") ?? 1);
    return new Response(`passing over the next ${discovery.drop} address discovery ask(s)\n`);
  }
  if (req.method === "GET" && path === "/_control/discovery-drop") {
    return Response.json({ dropped: discovery.dropped, answered: discovery.answered });
  }
  if (req.method === "POST" && path === "/_control/voice-discovery") {
    setDiscoveryOff(url.searchParams.has("off"));
    return new Response(`address discovery ${discoveryOff ? "ignored" : "answered"}\n`);
  }
  if (req.method === "POST" && path === "/_control/voice-drop") {
    const calls = [...voiceSockets].filter((ws) => !ws.data.stream && ws.data.callKey && !ws.data.silent);
    voiceRecovery.failures = Number(url.searchParams.get("failures") ?? 0);
    voiceRecovery.holdResume = url.searchParams.has("hold-resume");
    voiceRecovery.rateLimit = url.searchParams.has("rate-limit-reconnect");
    voiceRecovery.resumes = 0;
    voiceRecovery.limited = 0;
    const code = Number(url.searchParams.get("code") ?? 4015);
    const reason = code === 4015 ? "Voice server crashed." : "Call terminated.";
    for (const ws of calls) {
      if (url.searchParams.has("silent")) ws.data.silent = true;
      else ws.close(code, reason);
    }
    return new Response(`dropped ${calls.length} call connection(s)\n`, { status: calls.length ? 200 : 409 });
  }
  if (req.method === "POST" && path === "/_control/stream-drop") {
    // The server Alice streams to drops her stream's connection without a
    // word, as one restarting or draining does, or with ?code=N; with
    // ?silent it stops answering instead. ?viewer does it to the streams
    // she watches. With ?refuse it then refuses her resumes, for her to
    // identify again. The media goes on meanwhile, as Discord's does.
    const viewer = url.searchParams.has("viewer");
    const streaming = [...voiceSockets].filter((ws) =>
      ws.data.stream && !ws.data.silent && ws.data.stream.endsWith(`:${ALICE}`) !== viewer);
    streamRecovery.refuse = url.searchParams.has("refuse");
    streamRecovery.resumes = 0;
    streamRecovery.identifies = 0;
    const code = url.searchParams.get("code");
    for (const ws of streaming) {
      ws.data.dropped = true;
      if (url.searchParams.has("silent")) ws.data.silent = true;
      else if (code) ws.close(Number(code), "Stream server crashed.");
      else ws.terminate();
    }
    return new Response(`dropped ${streaming.length} stream connection(s)\n`, { status: streaming.length ? 200 : 409 });
  }
  if (req.method === "GET" && path === "/_control/stream-drop") {
    return Response.json({ resumes: streamRecovery.resumes, identifies: streamRecovery.identifies });
  }
  if (req.method === "GET" && path === "/_control/voice-drop") {
    return Response.json({ resumes: voiceRecovery.resumes, limited: voiceRecovery.limited });
  }
  if (req.method === "POST" && path === "/_control/voice-move") {
    // Discord moves Alice's call in the server to another voice server: it
    // names the new one, and the old one closes with 4014 once she's there.
    // Someone moving her to ?channel=ID on another voice server goes as on
    // Discord: her voice state says where, the old server closes her call
    // with 4014, and the new one is named 40 ms later.
    const state = voice.get(ALICE);
    if (!state?.guild) return new Response("Alice isn't in a server's voice channel\n", { status: 409 });
    const name = () => {
      setVoiceToken(MOVED_VOICE_TOKEN);
      for (const ws of sockets) {
        if (ws.data.session !== state.session) continue;
        send(ws, 0, { guild_id: state.guild, token: MOVED_VOICE_TOKEN, endpoint: voiceEndpoint(ws) }, "VOICE_SERVER_UPDATE");
      }
    };
    const to = url.searchParams.get("channel");
    if (!to) {
      name();
      return new Response("moved Alice's call\n");
    }
    state.channel = to;
    announce(ALICE);
    for (const ws of voiceSockets) if (!ws.data.stream && ws.data.callKey) ws.close(4014, "Disconnected.");
    setTimeout(name, 40);
    return new Response(`moved Alice to ${to}\n`);
  }
  if (req.method === "POST" && path === "/_control/voice-kick") {
    // Someone disconnects Alice from voice: her voice state has no
    // channel, and the voice server closes her call with 4014.
    const before = voice.get(ALICE);
    if (!before?.guild) return new Response("Alice isn't in a server's voice channel\n", { status: 409 });
    voice.delete(ALICE);
    moved(ALICE, before, origin);
    for (const ws of voiceSockets) if (!ws.data.stream && ws.data.callKey) ws.close(4014, "Disconnected.");
    return new Response("disconnected Alice from voice\n");
  }
  if (req.method === "POST" && path === "/_control/elsewhere") {
    // Alice joins the Lounge on another client, such as her phone, or
    // with ?leave leaves it there. Discord gives that client her voice
    // state, and the voice server ends calls of hers with 4014.
    const before = voice.get(ALICE);
    if (url.searchParams.has("leave")) {
      if (before?.session !== OTHER_CLIENT) return new Response("Alice isn't in voice on another client\n", { status: 409 });
      voice.delete(ALICE);
    } else {
      if (before) endStream(streamKey(before.guild, before.channel, ALICE), "user_requested");
      voice.set(ALICE, { guild: GUILD, channel: LOUNGE, self_mute: false, self_deaf: false, session: OTHER_CLIENT });
      for (const ws of voiceSockets) if (!ws.data.stream && ws.data.callKey) ws.close(4014, "Disconnected.");
    }
    moved(ALICE, before, origin);
    return new Response(url.searchParams.has("leave") ? "Alice left on another client\n" : "Alice joined the Lounge on another client\n");
  }
  if (req.method === "POST" && path === "/_control/stream-start") {
    // Someone in a call goes live, or with ?stop stops, as Alice's viewers see.
    const streamer = users[url.searchParams.get("user") ?? ""];
    const state = streamer && voice.get(streamer.id);
    if (!state) return new Response("name someone in a call\n", { status: 400 });
    const key = streamKey(state.guild, state.channel, streamer.id);
    if (url.searchParams.has("stop")) {
      endStream(key, "user_requested");
    } else {
      state.self_stream = true;
      streams.set(key, { viewers: new Set(), paused: false });
    }
    announce(streamer.id);
    return new Response(`${key}\n`);
  }
  if (req.method === "POST" && path === "/_control/stream-viewer") {
    // Someone starts watching, or with ?stop stops watching, a stream:
    // ?user=bob watches Alice's, or with &of=bob, Bob's.
    const viewer = users[url.searchParams.get("user") ?? ""];
    const streamer = users[url.searchParams.get("of") ?? "alice"];
    if (!viewer || !streamer) return new Response("name a user and a streamer\n", { status: 400 });
    const found = [...streams.entries()].find(([key]) => key.endsWith(`:${streamer.id}`));
    if (!found) return new Response("no such stream\n", { status: 409 });
    const [key, stream] = found;
    const decodes = url.searchParams.get("decodes")?.toUpperCase().split(",");
    stream.decodes ??= new Map();
    if (url.searchParams.has("stop")) {
      stream.viewers.delete(viewer.id);
      stream.decodes.delete(viewer.id);
    } else {
      stream.viewers.add(viewer.id);
      if (decodes) stream.decodes.set(viewer.id, decodes);
    }
    for (const record of received.values()) if (record.stream === key) chooseStreamCodec(record);
    dispatch("STREAM_UPDATE", wireStream(key, stream));
    return new Response(`${[...stream.viewers].length} watching ${key}\n`);
  }
  if (req.method === "POST" && path === "/_control/stream-move") {
    // Discord moves a stream Alice is in to another server, named by a new
    // STREAM_CREATE, then STREAM_SERVER_UPDATE.
    const key = (await req.text()).trim();
    const stream = streams.get(key);
    const state = voice.get(ALICE);
    if (!stream || !state) return new Response("no such stream\n", { status: 409 });
    for (const ws of sockets) {
      if (ws.data.session !== state.session) continue;
      send(ws, 0, { ...wireStream(key, stream), rtc_server_id: "fake-rtc-moved" }, "STREAM_CREATE");
      send(ws, 0, streamServer(ws, key), "STREAM_SERVER_UPDATE");
    }
    return new Response(`moved ${key}\n`);
  }

  return null;
}
