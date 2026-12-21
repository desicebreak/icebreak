// Showcase posts: embeds, media, voice messages and videos.
import { readFileSync } from "node:fs";
import {
  EMOJI_PARTY,
  EMOJI_TALK,
  fixtures,
  GENERAL,
  STICKER_BOUNCE,
  STICKER_LOTTIE,
  STICKER_WAVE,
} from "../base/config.ts";
import { relationships, users } from "../base/users.ts";
import { iso, snowflake } from "../base/ids.ts";
import { wireUser } from "../base/looks.ts";
import { bouncing, crc32, png, sunset } from "../base/images.ts";
import { addFile, contentType } from "../chat/files.ts";
import { messages, post, type Message } from "../chat/messages.ts";
import { dispatch } from "../gateway/gateway.ts";
import { proxied, statusBot } from "./external.ts";
import { dispatched, previewUpdate } from "../chat/wire_message.ts";

const ARTICLE = "https://example.com/news/bridges";

function articleEmbed(origin: string) {
  return {
    type: "article",
    url: ARTICLE,
    title: "City opens its first bridge for bikes only",
    description: "The 300-metre crossing links the old town to the station, and **cars** are kept off it for good.",
    color: 0x2b6cb0,
    provider: { name: "Example News" },
    thumbnail: proxied(origin, "bridge", 1200, 630),
  };
}

export function postEmbeds(origin: string, channel = GENERAL) {
  const now = Date.now();
  const article = post(channel, users.bob, `Have you seen this? ${ARTICLE}`, now);
  dispatch("MESSAGE_CREATE", dispatched(article, origin));
  // Discord fetches the page after the message is sent, then updates it.
  setTimeout(() => {
    article.embeds = (origin) => [articleEmbed(origin)];
    dispatch("MESSAGE_UPDATE", previewUpdate(article, origin));
  }, 800);
  const video = post(channel, users.bob, "This one too https://www.youtube.com/watch?v=talk", now + 1, {
    embeds: (origin) => [
      {
        type: "video",
        url: "https://www.youtube.com/watch?v=talk",
        title: "Building a bike bridge in 90 seconds",
        description: "A time-lapse of the whole build.",
        color: 0xff0000,
        provider: { name: "YouTube", url: "https://www.youtube.com" },
        author: { name: "Example City", url: "https://www.youtube.com/@example" },
        thumbnail: proxied(origin, "timelapse", 1280, 720),
        video: { url: "https://www.youtube.com/embed/icebreak", width: 1280, height: 720 },
      },
    ],
  });
  dispatch("MESSAGE_CREATE", dispatched(video, origin));
  const gif = post(channel, users.bob, "https://tenor.com/view/bike-gif-1", now + 2, {
    embeds: (origin) => [
      {
        type: "gifv",
        url: "https://tenor.com/view/bike-gif-1",
        provider: { name: "Tenor", url: "https://tenor.co" },
        thumbnail: proxied(origin, "bike-gif", 498, 280),
        video: { url: "https://media.tenor.com/bike.mp4", proxy_url: `${origin}/external/bike-gif/video.mp4`, width: 498, height: 280 },
      },
    ],
  });
  dispatch("MESSAGE_CREATE", dispatched(gif, origin));
  const card = post(channel, statusBot, "", now + 3, {
    embeds: (origin) => [
      {
        type: "rich",
        title: "Server status",
        url: "https://status.example.com",
        description: "## All systems normal\nEverything is running. Ask <@" + users.bob.id + "> if something looks off.\n```\nweb  ok\napi  ok\n```",
        color: 0x57f287,
        fields: [
          { name: "Uptime", value: "**99.98%**", inline: true },
          { name: "Players", value: "42", inline: true },
          { name: "Region", value: "Europe", inline: true },
          { name: "Notes", value: "> Maintenance on Sunday, see https://status.example.com/maintenance", inline: false },
        ],
        footer: { text: "Status Bot" },
        timestamp: iso(now),
        thumbnail: proxied(origin, "status", 256, 256),
      },
    ],
  });
  dispatch("MESSAGE_CREATE", dispatched(card, origin));
}

/** A custom emoji or sticker: a ring of colour picked from its id, transparent around it. */
export function badge(id: string, size: number): Uint8Array {
  const hue = crc32(new TextEncoder().encode(id));
  const color = [(hue >>> 16) & 255, (hue >>> 8) & 255, hue & 255].map((c) => 96 + (c % 160));
  return png(size, size, (x, y) => {
    const distance = Math.hypot(x + 0.5 - size / 2, y + 0.5 - size / 2) / (size / 2);
    if (distance > 1) return [0, 0, 0, 0];
    if (distance > 0.8) return [...color.map((c) => c >> 1), 255];
    return distance < 0.35 ? [255, 255, 255, 255] : [...color, 255];
  });
}

export function postShowcase(origin: string) {
  const now = Date.now();
  const send = (message: Message) => dispatch("MESSAGE_CREATE", dispatched(message, origin));
  send(post(GENERAL, users.bob, "The ending: ||the butler did it||, and ||**nobody** saw it coming||.", now));
  send(post(GENERAL, users.bob, `Ship it <:talk:${EMOJI_TALK}> today <a:party:${EMOJI_PARTY}>`, now + 1));
  const jumbo = post(GENERAL, users.bob, `<:talk:${EMOJI_TALK}><a:party:${EMOJI_PARTY}>`, now + 2);
  jumbo.reactions.push({ name: "talk", id: EMOJI_TALK, users: new Set([users.carol.id]) });
  send(jumbo);
  send(post(GENERAL, users.bob, "", now + 3, {
    stickers: [
      { id: STICKER_WAVE, name: "Wave", format_type: 1 },
      { id: STICKER_BOUNCE, name: "Bounce", format_type: 4 },
      { id: STICKER_LOTTIE, name: "Lottie", format_type: 3 },
    ],
  }));
  const dance = addFile({
    id: snowflake(now + 3, 2),
    channel: GENERAL,
    filename: "dance.gif",
    contentType: "image/gif",
    data: bouncing(120, 12, [255, 191, 71]),
    width: 120,
    height: 120,
  });
  send(post(GENERAL, users.bob, "It moves", now + 3, { files: [dance] }));
  const hidden = addFile({
    id: snowflake(now + 4, 1),
    channel: GENERAL,
    filename: "SPOILER_sunset.png",
    contentType: "image/png",
    data: sunset(800, 500),
    width: 800,
    height: 500,
    draw: sunset,
  });
  send(post(GENERAL, users.bob, "Don't look", now + 4, { files: [hidden] }));
  send(post(GENERAL, users.bob, "As the welcome said", now + 5, { reply: messages.get(GENERAL)![0]!.id }));
  relationships.set(users.dave.id, 2);
  dispatch("RELATIONSHIP_ADD", { id: users.dave.id, type: 2, nickname: null, user: wireUser(users.dave), since: iso(now) });
  send(post(GENERAL, users.dave, "Alice, you can't see this", now + 6));
}

// A clip with sound, as people attach them: six seconds of test pattern and
// beeps. Its poster, which Discord's proxy makes from the first frame, is
// drawn here instead.
export const clip = readFileSync(new URL("video-clip.mp4", fixtures));

/** Bob's voice message: IS_VOICE_MESSAGE, and one Ogg Opus attachment. */
export function postVoiceMessage(origin: string, channel: string) {
  const now = Date.now();
  const recording = addFile({
    id: snowflake(now, 1),
    channel,
    filename: "voice-message.ogg",
    contentType: "audio/ogg",
    data: new Uint8Array(readFileSync(new URL("voice-tone.ogg", fixtures))),
    // A steady tone that swells in and fades out.
    voice: { seconds: 2.0065, waveform: Uint8Array.from({ length: 40 }, (_, i) => Math.min(200, 40 * Math.min(i + 1, 40 - i))) },
  });
  dispatch("MESSAGE_CREATE", dispatched(post(channel, users.bob, "", now, { files: [recording], flags: 1 << 13 }), origin));
}

/** Three seconds of a soft 440 Hz tone, as a 16-bit mono WAV at 44.1 kHz. */
function toneWav(): Uint8Array {
  const rate = 44_100;
  const frames = rate * 3;
  const wav = Buffer.alloc(44 + frames * 2);
  wav.write("RIFF", 0);
  wav.writeUInt32LE(36 + frames * 2, 4);
  wav.write("WAVEfmt ", 8);
  wav.writeUInt32LE(16, 16);
  wav.writeUInt16LE(1, 20);
  wav.writeUInt16LE(1, 22);
  wav.writeUInt32LE(rate, 24);
  wav.writeUInt32LE(rate * 2, 28);
  wav.writeUInt16LE(2, 32);
  wav.writeUInt16LE(16, 34);
  wav.write("data", 36);
  wav.writeUInt32LE(frames * 2, 40);
  for (let at = 0; at < frames; at++) {
    // Swells in and fades out over a tenth of a second.
    const edge = Math.min(1, at / 4410, (frames - at) / 4410);
    wav.writeInt16LE(Math.round(Math.sin((2 * Math.PI * 440 * at) / rate) * 3000 * edge), 44 + at * 2);
  }
  return new Uint8Array(wav);
}

export function postSounds(origin: string, channel: string) {
  const now = Date.now();
  const sounds: [string, Uint8Array][] = [
    ["chime.mp3", new Uint8Array(readFileSync(new URL("soundboard-tone.mp3", fixtures)))],
    ["tone.ogg", new Uint8Array(readFileSync(new URL("voice-tone.ogg", fixtures)))],
    ["tone.wav", toneWav()],
  ];
  const attached = sounds.map(([filename, data], index) =>
    addFile({ id: snowflake(now, 1 + index), channel, filename, contentType: contentType(filename), data }),
  );
  dispatch("MESSAGE_CREATE", dispatched(post(channel, users.bob, "Some sounds", now, { files: attached }), origin));
}

export function postVideo(origin: string, channel: string) {
  const now = Date.now();
  const video = addFile({
    id: snowflake(now, 1),
    channel,
    filename: "clip.mp4",
    contentType: "video/mp4",
    data: new Uint8Array(clip),
    width: 480,
    height: 270,
    draw: sunset,
  });
  const watch = post(channel, users.bob, "Watch this", now, { files: [video] });
  dispatch("MESSAGE_CREATE", dispatched(watch, origin));
  // Carol forwards it: the forward's own content is empty.
  dispatch("MESSAGE_CREATE", dispatched(post(channel, users.carol, "", now + 2, { forward: watch.id }), origin));
  // vxtwitter's card for a post with a video: rich, with the video the
  // proxy has beside a thumbnail.
  const link = "https://vxtwitter.com/bob/status/1";
  const linked = post(channel, users.bob, link, now + 1, {
    embeds: (origin) => [
      {
        type: "rich",
        url: link,
        description: "Six seconds of test pattern",
        color: 0x1da1f2,
        author: { name: "Bob (@bob)", url: link },
        footer: { text: "vxTwitter / fixvx" },
        thumbnail: proxied(origin, "post", 1280, 720),
        video: { url: "https://vxtwitter.com/tvid/1", proxy_url: `${origin}/external/post/video.mp4`, width: 480, height: 270 },
      },
    ],
  });
  dispatch("MESSAGE_CREATE", dispatched(linked, origin));
}
