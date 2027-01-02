// The GIF picker's catalog and links to GIFs.
import { readMedia } from "../../fake_discord_env.ts";
import { env } from "../base/config.ts";

// GIFs for the picker, as Discord's /gifs endpoints give them from its
// provider: testing/fixtures/gifs' pictures, each found by the terms it has.
// Searching "nothing" finds none. The provider's pages are Klipy's; the
// pictures come from the fake, as /_gifs/NAME.webp.
export const gifCatalog: { name: string; terms: string[]; width: number; height: number }[] = [
  { name: "cat", terms: ["cat", "happy", "cute"], width: 220, height: 124 },
  { name: "dog", terms: ["dog", "happy", "cute"], width: 220, height: 220 },
  { name: "dance", terms: ["dance", "party", "happy"], width: 220, height: 293 },
  { name: "wave", terms: ["wave", "hello", "hi"], width: 220, height: 165 },
  { name: "party", terms: ["party", "dance", "celebrate"], width: 220, height: 124 },
  { name: "wow", terms: ["wow", "surprised", "omg"], width: 220, height: 220 },
  { name: "sad", terms: ["sad", "cry"], width: 220, height: 165 },
  { name: "laugh", terms: ["laugh", "lol", "happy"], width: 220, height: 293 },
  { name: "thumbs", terms: ["thumbs up", "yes", "ok"], width: 220, height: 124 },
  { name: "spin", terms: ["spin", "dance", "wow"], width: 220, height: 220 },
];

/** The trending terms the picker's home shows, each as a category. */
export const gifCategories = ["happy", "dance", "wow", "sad", "cute", "party"];

/** What POST /gifs/select reported, for GET /_control/gif-selects. */
export const gifSelects: { id: string; q: string }[] = [];

export function wireGif(gif: (typeof gifCatalog)[number], origin: string) {
  const index = gifCatalog.indexOf(gif);
  return {
    id: String(9100 + index), title: "", url: `https://klipy.com/gifs/${gif.name}-${9100 + index}`,
    src: `${origin}/_gifs/${gif.name}.webp`, gif_src: `${origin}/_gifs/${gif.name}.webp`,
    preview: `${origin}/_gifs/${gif.name}.webp`, width: gif.width, height: gif.height,
  };
}

export function gifsFor(query: string) {
  const q = query.trim().toLowerCase();
  if (!q || q === "nothing") return [];
  return gifCatalog.filter((gif) => gif.name.startsWith(q) || gif.terms.some((term) => term.startsWith(q)));
}

// An env's favourite GIFs, each a Tenor page by its file's name, served
// from /_favorites/N.gif; sent, one carries a gifv embed of its picture.
// The picker shows the highest order first, so the env's first gets it.
export const envFavorites = env?.env.favoriteGifs?.map((favorite, i) => {
  const [path, size] = typeof favorite === "string" ? [favorite] : [favorite.file, favorite];
  const name = path.split("/").pop()!.replace(/\.[^.]+$/, "").toLowerCase().replace(/[^a-z0-9]+/g, "-");
  return {
    url: `https://tenor.com/view/${name}-gif-${9200 + i}`,
    extension: path.split(".").pop()!.toLowerCase(),
    media: readMedia(env.dir, path, size && { width: size.width, height: size.height }),
  };
});

/** A direct link to a GIF provider's file, as a favourite may be kept by. */
export function linkedGif(name: string, extension: string): string {
  return `https://static.klipy.com/ii/${name}.${extension}`;
}

// A direct link to a picture that moves unfurls into an image embed: the
// picture as its thumbnail, through the media proxy, flagged IS_ANIMATED.
export function linkedGifEmbed(content: string, origin: string) {
  const m = content.trim().match(/^https:\/\/static\.klipy\.com\/ii\/([a-z]+)\.(webp|gif)$/);
  const gif = m && [...gifCatalog, { name: "hello", width: 220, height: 165 }].find((gif) => gif.name === m[1]);
  if (!m || !gif) return null;
  const link = linkedGif(gif.name, m[2]!);
  return {
    type: "image", url: link,
    thumbnail: {
      url: link, proxy_url: `${origin}/external/klipy/https/static.klipy.com/ii/${gif.name}.${m[2]}`,
      width: gif.width, height: gif.height, content_type: `image/${m[2]}`, flags: 1 << 5,
    },
  };
}
