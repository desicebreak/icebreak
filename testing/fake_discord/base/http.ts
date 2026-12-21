// JSON and empty answers, 404s and serving attachments.
import { files, scaled } from "../chat/files.ts";

// --- HTTP -------------------------------------------------------------------

export const json = (body: unknown, status = 200) => Response.json(body, { status });

export const empty = () => new Response(null, { status: 204 });

export const notFound = (message = "404: Not Found", code = 0) => json({ message, code }, 404);

export function unknown(req: Request, path: string): Response {
  console.error(`unhandled: ${req.method} ${path}`);
  return notFound();
}

export function serveFile(path: string, url: URL, range: string | null): Response {
  const file = files.get(decodeURIComponent(path));
  if (!file) return notFound();
  let data = file.data;
  const width = Number(url.searchParams.get("width"));
  const height = Number(url.searchParams.get("height"));
  if (file.draw && width > 0 && height > 0 && width <= 4096 && height <= 4096) {
    const key = `${path}@${width}x${height}`;
    data = scaled.get(key) ?? file.draw(width, height);
    scaled.set(key, data);
  }
  return servePart(data, file.contentType, range);
}

// A file, or the part a Range header asks for, as Discord's CDN answers it:
// 206 with Content-Range for `bytes=FROM-` or `bytes=FROM-TO`, 416 past
// the end.
export function servePart(data: Uint8Array, contentType: string, range: string | null): Response {
  const headers = { "content-type": contentType, "accept-ranges": "bytes" };
  const asked = range?.match(/^bytes=(\d+)-(\d*)$/);
  if (!asked) return new Response(data, { headers });
  const from = Number(asked[1]);
  const to = Math.min(asked[2] ? Number(asked[2]) : data.length - 1, data.length - 1);
  if (from >= data.length || to < from) {
    return new Response(null, { status: 416, headers: { "content-range": `bytes */${data.length}` } });
  }
  return new Response(data.subarray(from, to + 1), {
    status: 206,
    headers: { ...headers, "content-range": `bytes ${from}-${to}/${data.length}` },
  });
}
