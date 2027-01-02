// The CDN: external pictures, sounds, stickers and emoji.
import { bouncing } from "../base/images.ts";
import { EMOJI_PARTY } from "../base/config.ts";
import { notFound } from "../base/http.ts";
import { cdnDelay } from "../chat/history_inputs.ts";
import { expressions } from "../guild/expressions.ts";
import { DEFAULT_SOUNDS, serverSounds, soundFiles } from "../voice/soundboard.ts";
import { serveExternal } from "../app/external.ts";
import { badge } from "../app/posts_embeds.ts";

export async function cdnRoutes(req: Request, path: string, origin: string, url: URL): Promise<Response | null> {
  if (req.method === "GET" && path.startsWith("/external/")) {
    return serveExternal(path, url, req.headers.get("range")) ?? notFound();
  }
  // Discord's CDN: soundboard sounds.
  const sound = req.method === "GET" ? path.match(/^\/soundboard-sounds\/(\d+)$/) : null;
  if (sound) {
    if (DEFAULT_SOUNDS.some((found) => found.sound_id === sound[1])) {
      return new Response(soundFiles.mp3, { headers: { "content-type": "audio/mpeg" } });
    }
    if (serverSounds.some((found) => found.sound_id === sound[1])) {
      return new Response(soundFiles.ogg, { headers: { "content-type": "audio/ogg" } });
    }
    return notFound();
  }
  // Discord's CDN: custom emoji and stickers.
  const lottie = req.method === "GET" ? path.match(/^\/stickers\/(\d+)\.json$/) : null;
  if (lottie) {
    if (cdnDelay > 0) await Bun.sleep(cdnDelay);
    const uploaded = expressions.pictures.get(lottie[1]!);
    return new Response(uploaded?.data ?? Bun.file(new URL("../../fixtures/sticker.json", import.meta.url)), {
      headers: { "content-type": "application/json" },
    });
  }
  const emoji = req.method === "GET" ? path.match(/^\/(emojis|stickers)\/(\d+)\.(png|gif|webp)$/) : null;
  if (emoji) {
    if (cdnDelay > 0) await Bun.sleep(cdnDelay);
    const size = Math.min(Number(url.searchParams.get("size")) || 128, 512);
    const uploaded = expressions.pictures.get(emoji[2]!);
    if (uploaded) return new Response(uploaded.data, { headers: { "content-type": uploaded.type } });
    // An emoji uploaded as an animated WebP has no other format, and moves
    // only when asked to.
    if (emoji[2] === EMOJI_PARTY) {
      if (emoji[3] !== "webp") return new Response("", { status: 415 });
      if (url.searchParams.get("animated") === "true") {
        return new Response(Bun.file(new URL("../../fixtures/gifs/wave.webp", import.meta.url)), {
          headers: { "content-type": "image/webp" },
        });
      }
    }
    if (emoji[3] === "gif") {
      return new Response(bouncing(size, 10, [124, 196, 255]), { headers: { "content-type": "image/gif" } });
    }
    return new Response(badge(emoji[2]!, size), { headers: { "content-type": "image/png" } });
  }

  return null;
}
