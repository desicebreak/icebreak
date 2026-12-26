// Files that don't come as asked, so a download's carrying on can be tested.
import { servePart } from "../base/http.ts";

/** What becomes of the next requests for files, in order. */
let faults: ("503" | "cut")[] = [];

/** POST /_control/cdn-faults?next=503,cut: the next request for a file is
 * answered 503, and the one after stops halfway. GET says which are left. */
export function cdnFaults(req: Request, url: URL): Response {
  if (req.method === "POST") {
    faults = (url.searchParams.get("next") ?? "").split(",").filter((fault) => fault === "503" || fault === "cut");
  }
  return Response.json(faults);
}

/** `response`, or what the next fault makes of it. */
export async function faulty(response: Response): Promise<Response> {
  const fault = faults.shift();
  if (!fault) return response;
  if (fault === "503") return new Response("the CDN is failing\n", { status: 503 });
  const data = new Uint8Array(await response.arrayBuffer());
  const half = data.slice(0, Math.ceil(data.length / 2));
  const { status } = response;
  const headers = new Headers(servePart(half, response.headers.get("content-type") ?? "", null).headers);
  const range = response.headers.get("content-range");
  if (range) headers.set("content-range", range);
  let sent = false;
  const body = new ReadableStream({
    async pull(controller) {
      if (!sent) {
        sent = true;
        controller.enqueue(half);
        return;
      }
      await Bun.sleep(50);
      controller.error(new Error("cut short"));
    },
  });
  return new Response(body, { status, headers });
}
