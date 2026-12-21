// Pictures proxied from other sites.
import { readFileSync } from "node:fs";
import { fixtures } from "../base/config.ts";
import type { User } from "../base/users.ts";
import { crc32, png } from "../base/images.ts";
import { notFound, servePart } from "../base/http.ts";
import { scaled } from "../chat/files.ts";
import { clip } from "./posts_embeds.ts";

// --- Embeds -----------------------------------------------------------------

// A bot that posts cards; it shares no server member list with anyone.
export const statusBot: User = { id: "1400000000000000007", username: "statusbot", global_name: "Status Bot", avatar: null, bot: true };

/** An embed picture as Discord's proxy gives it: drawn here at any size. */
export function proxied(origin: string, name: string, width: number, height: number) {
  return {
    url: `https://example.com/${name}.png`,
    proxy_url: `${origin}/external/${name}/${width}x${height}.png`,
    width,
    height,
    content_type: "image/png",
  };
}

// A GIF as Tenor serves it, an MP4: three seconds into the Mandelbrot set.
const gifVideo = readFileSync(new URL("gif-mandelbrot.mp4", fixtures));

// Serves /external/{name}/{width}x{height}.png at its size, or at the
// width and height asked for, as the media proxy scales, and a GIF's video
// at /external/{name}/video.mp4, the linked post's clip at
// /external/post/video.mp4, and a GIF provider's file linked directly at
// /external/klipy/https/static.klipy.com/ii/{name}.{webp,gif}.
export function serveExternal(path: string, url: URL, range: string | null): Response | undefined {
  const linked = path.match(/^\/external\/klipy\/https\/static\.klipy\.com\/ii\/([a-z]+)\.(webp|gif)$/);
  if (linked) {
    try {
      const data = readFileSync(new URL(`gifs/${linked[1]}.${linked[2]}`, fixtures));
      return new Response(data, { headers: { "content-type": `image/${linked[2]}` } });
    } catch {
      return undefined;
    }
  }
  if (/^\/external\/[\w-]+\/video\.mp4$/.test(path)) {
    const data = path === "/external/post/video.mp4" ? clip : gifVideo;
    return servePart(data, "video/mp4", range);
  }
  const m = path.match(/^\/external\/([\w-]+)\/(\d+)x(\d+)\.png$/);
  if (!m) return undefined;
  let [width, height] = [Number(m[2]), Number(m[3])];
  const [askedWidth, askedHeight] = [Number(url.searchParams.get("width")), Number(url.searchParams.get("height"))];
  if (askedWidth > 0 && askedHeight > 0) [width, height] = [askedWidth, askedHeight];
  if (width > 4096 || height > 4096) return notFound();
  const key = `${path}@${width}x${height}`;
  let data = scaled.get(key);
  if (!data) {
    const hue = crc32(new TextEncoder().encode(m[1]!));
    const light = [(hue >>> 16) & 255, (hue >>> 8) & 255, hue & 255].map((c) => 96 + (c % 160));
    const dark = light.map((c) => c >> 1);
    data = png(width, height, (x, y) => [...((x / width) * 0.6 + (y / height) * 0.4 < 0.5 ? light : dark), 255]);
    scaled.set(key, data);
  }
  return new Response(data, { headers: { "content-type": "image/png" } });
}
