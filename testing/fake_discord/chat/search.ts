// Message search and its indexing.
import { json } from "../base/http.ts";
import type { Message } from "./messages.ts";
import { threads, wireThread } from "./threads.ts";
import { pins } from "../seed/history.ts";

/** What a search's query string asks of a message, as Discord's search
 *  takes it: `content`, and each of `author_id`, `mentions`, `has`,
 *  `author_type`, `link_hostname`, `attachment_extension` and
 *  `attachment_filename` repeated for several, a `has` or `author_type`
 *  with a leading `-` asking for messages without it, `min_id`, `max_id`
 *  and `pinned`. */
export function searchFilter(url: URL): (message: Message) => boolean {
  const params = url.searchParams;
  const content = (params.get("content") ?? "").toLowerCase();
  const authors = params.getAll("author_id");
  const mentioned = params.getAll("mentions");
  const has = params.getAll("has");
  const authorTypes = params.getAll("author_type");
  const hosts = params.getAll("link_hostname").map((host) => host.toLowerCase());
  const extensions = params.getAll("attachment_extension").map((extension) => extension.toLowerCase());
  const filenames = params.getAll("attachment_filename").map((name) => name.toLowerCase());
  const min = params.get("min_id");
  const max = params.get("max_id");
  const pinned = params.get("pinned");
  // The fake has no webhooks' messages.
  const authorType = (message: Message) => (message.author.bot ? "bot" : "user");
  const linksTo = (message: Message, host: string) =>
    [...message.content.matchAll(/https?:\/\/([^\/\s]+)/g)].some(([, found]) => {
      const name = found!.toLowerCase();
      return name === host || name.endsWith(`.${host}`);
    });
  const asks = (values: string[], holds: (value: string) => boolean) =>
    values.filter((value) => !value.startsWith("-")).every(holds) &&
    values.filter((value) => value.startsWith("-")).every((value) => !holds(value.slice(1)));
  const carries = (message: Message, what: string) => {
    const types = message.files.map((file) => file.contentType);
    switch (what) {
      case "image": return types.some((type) => type.startsWith("image/"));
      case "video": return types.some((type) => type.startsWith("video/"));
      case "sound": return types.some((type) => type.startsWith("audio/"));
      case "file": return message.files.length > 0;
      case "embed": return (message.embeds?.("").length ?? 0) > 0;
      case "link": return /https?:\/\//.test(message.content);
      case "sticker": return (message.stickers?.length ?? 0) > 0;
      case "poll": return !!message.poll;
      default: return false;
    }
  };
  return (message) =>
    message.content.toLowerCase().includes(content) &&
    (!authors.length || authors.includes(message.author.id)) &&
    mentioned.every((id) => message.content.includes(`<@${id}>`)) &&
    asks(has, (what) => carries(message, what)) &&
    (!authorTypes.filter((type) => !type.startsWith("-")).length ||
      authorTypes.includes(authorType(message))) &&
    !authorTypes.includes(`-${authorType(message)}`) &&
    hosts.every((host) => linksTo(message, host)) &&
    extensions.every((extension) => message.files.some((file) => file.filename.toLowerCase().endsWith(`.${extension}`))) &&
    filenames.every((name) => message.files.some((file) => file.filename.toLowerCase().includes(name))) &&
    (!min || BigInt(message.id) > BigInt(min)) &&
    (!max || BigInt(message.id) < BigInt(max)) &&
    (pinned === null || (pins.get(message.channel)?.some((pin) => pin.message.id === message.id) ?? false) === (pinned === "true"));
}

// DMs and servers searched once, which Discord has indexed.
export const indexed = new Set<string>();

/** Each message search's query string, as GET /_control/searches lists them. */
export const searches: string[] = [];

/** Discord's answer while it indexes what's searched: 202, with the
 *  Retry-After its client reads. */
export const stillIndexing = () =>
  Response.json(
    { message: "Index not yet available. Try again later", code: 110000, documents_indexed: 0, retry_after: 1 },
    { status: 202, headers: { "Retry-After": "1" } },
  );

/** A search's page of what it found, newest first unless it asks for the
 *  oldest; by relevance the fake keeps the newest first. */
export function searchPage(url: URL, found: Message[], wire: (message: Message) => unknown) {
  if (url.searchParams.get("sort_by") === "timestamp" && url.searchParams.get("sort_order") === "asc") found.reverse();
  const offset = Number(url.searchParams.get("offset") ?? 0);
  const page = found.slice(offset, offset + 25);
  return json({
    analytics_id: "fake",
    doing_deep_historical_index: false,
    total_results: found.length,
    messages: page.map((message) => [wire(message)]),
    // The threads the page's messages are in, as Discord sends them.
    threads: [...new Set(page.map((message) => message.channel))]
      .flatMap((id) => (threads.has(id) ? [wireThread(threads.get(id)!)] : [])),
  });
}
