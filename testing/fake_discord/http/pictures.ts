// Pictures: GIFs, effects, collectibles, avatars and icons.
import { faulty } from "./cdn_faults.ts";
import { collectibleAnimations, fixtures, setCollectibleAnimations } from "../base/config.ts";
import { collectiblePicture, COLLECTIBLES_PATH, effectPicture, profileEffects } from "../base/looks.ts";
import { badgePack, picture, png, tagBadge } from "../base/images.ts";
import { notFound, serveFile } from "../base/http.ts";
import { uploadedPictures } from "../chat/members.ts";
import { envFavorites, gifSelects } from "../app/gifs.ts";

export async function pictureRoutes(req: Request, path: string, origin: string, url: URL): Promise<Response | null> {
  // The GIF provider's pictures.
  const gif = req.method === "GET" ? path.match(/^\/_gifs\/([a-z]+)\.(webp|gif)$/) : null;
  if (gif) {
    const file = Bun.file(new URL(`gifs/${gif[1]}.${gif[2]}`, fixtures));
    if (!(await file.exists())) return notFound();
    return new Response(file, { headers: { "content-type": `image/${gif[2]}` } });
  }
  const favorite = req.method === "GET" ? path.match(/^\/_favorites\/(\d+)\.(gif|webp|mp4|webm|png|jpg)$/) : null;
  const favoriteGif = favorite && envFavorites?.[Number(favorite[1])];
  if (favoriteGif) {
    return new Response(favoriteGif.media.data, { headers: { "content-type": favoriteGif.media.contentType } });
  }
  if (path === "/_control/gif-selects") return Response.json(gifSelects);
  if (req.method === "GET" && path.startsWith("/media/attachments/")) {
    return faulty(serveFile(path.slice("/media/attachments/".length), url, req.headers.get("range")));
  }
  // Discord's CDN: server icons, avatars and banners, and those uploaded
  // as they came.
  // Discord's own assets, such as the large pictures of badges' levels.
  if (req.method === "GET" && /^\/assets\/content\/[0-9a-f]+\.svg$/.test(path)) {
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="156" height="100" viewBox="0 0 156 100"><rect width="156" height="100" rx="16" fill="#7a8a99"/></svg>`;
    return new Response(svg, { headers: { "content-type": "image/svg+xml" } });
  }
  // A badge pack's picture, as Discord lays five badges out on one: three over
  // two, here a disc in a colour of its own for each.
  if (req.method === "GET" && /^\/assets\/content\/[0-9a-f]{64}\.png$/.test(path)) {
    return new Response(badgePack(path), { headers: { "content-type": "image/png" } });
  }
  // A saved tag's badge: its two colours.
  const badge = req.method === "GET" ? path.match(/^\/clan-badges\/\d+\/tag\d+c([0-9a-f]{6})([0-9a-f]{6})\.png$/i) : null;
  if (badge) return new Response(tagBadge(badge[1]!, badge[2]!), { headers: { "content-type": "image/png" } });
  // Activities' pictures: games' icons and assets, and Spotify's covers.
  const effectLayer = req.method === "GET" ? path.match(/^\/assets\/profile_effects\/(\d+)\/(\w+)\.png$/) : null;
  if (effectLayer && profileEffects.has(effectLayer[1]!)) {
    return new Response(effectPicture(effectLayer[2]!), { headers: { "content-type": "image/png" } });
  }
  // A frame's layers: a brass bar with a knob for the staple, and a
  // brass edge down either side for the border.
  const frameLayer = req.method === "GET" ? path.match(/^\/media\/v1\/collectibles-shop\/(\d+)\/([12])\/static$/) : null;
  if (frameLayer) {
    const brass = [196, 150, 60, 255];
    const picture = frameLayer[2] === "1"
      ? png(460, 110, (x, y) => (y > 70 && y < 90) || Math.hypot(x - 230, y - 60) < 40 ? brass : [0, 0, 0, 0])
      : png(460, 200, (x) => x < 14 || x >= 446 ? brass : [0, 0, 0, 0]);
    return new Response(picture, { headers: { "content-type": "image/png" } });
  }
  const movingProfileImage = req.method === "GET"
    && /^\/(banners\/\d+|icons\/\d+|avatars\/\d+|guilds\/\d+\/users\/\d+\/(avatars|banners))\/a_[a-z0-9]+\.gif$/.test(path);
  if (movingProfileImage) {
    return new Response(Bun.file(new URL("gifs/hello.gif", fixtures)), { headers: { "content-type": "image/gif" } });
  }
  const collectible = req.method === "GET" ? path.match(COLLECTIBLES_PATH) : null;
  if (collectible) {
    if (collectible[2] === "animated") setCollectibleAnimations(collectibleAnimations + 1);
    return new Response(collectiblePicture(collectible[1]!, collectible[2] === "animated"), { headers: { "content-type": "image/png" } });
  }
  if (req.method === "GET" && /^\/(app-icons\/\d+\/[a-z0-9]+\.png|app-assets\/\d+\/[a-z0-9]+\.(png|webp)|spotify\/[A-Za-z0-9]+)$/.test(path)) {
    return new Response(picture(path, url.searchParams.get("size") === "512" ? 512 : 128), { headers: { "content-type": "image/png" } });
  }
  if (req.method === "GET" && /^\/(icons\/\d+|avatars\/\d+|banners\/\d+|splashes\/\d+|role-icons\/\d+|clan-badges\/\d+|badge-icons|embed\/avatars|guilds\/\d+\/users\/\d+\/(avatars|banners))\/[^/]+\.png$/.test(path)) {
    const uploaded = uploadedPictures.get(path.slice(path.lastIndexOf("/") + 1, -".png".length));
    if (uploaded) return new Response(uploaded.data, { headers: { "content-type": uploaded.type } });
    const side = url.searchParams.get("size") === "512" ? 512 : 128;
    return new Response(picture(path, side), { headers: { "content-type": "image/png" } });
  }

  return null;
}
