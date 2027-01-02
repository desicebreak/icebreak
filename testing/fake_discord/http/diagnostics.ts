// What the control routes report: typing, acks, requests and the device cookie.
import { GENERAL } from "../base/config.ts";
import { users } from "../base/users.ts";
import { post } from "../chat/messages.ts";
import { sample } from "../chat/history_inputs.ts";
import { dispatch } from "../gateway/gateway.ts";
import { dispatched } from "../chat/wire_message.ts";

// --- Control ----------------------------------------------------------------

export let chat: ReturnType<typeof setInterval> | undefined;
export function setChat<T extends typeof chat>(value: T): T {
  chat = value;
  return value;
}

export let busy: ReturnType<typeof setInterval> | undefined;
export function setBusy<T extends typeof busy>(value: T): T {
  busy = value;
  return value;
}

export let busyCount = 0;
export function setBusyCount<T extends typeof busyCount>(value: T): T {
  busyCount = value;
  return value;
}

// Channels Alice said she was typing in, oldest first.
export const typed: string[] = [];

// Each read acknowledgement's channels, oldest first.
export const acks: string[][] = [];

/** Alice's manual acknowledgements, Mark Unread's, oldest first. */
export const manualAcks: { channel_id: string; message_id: string; mention_count: number }[] = [];

let chatCount = 0;

export function chatTick(origin: string) {
  const message = post(GENERAL, users.bob, `Live ${sample(chatCount)}`, Date.now());
  chatCount++;
  dispatch("MESSAGE_CREATE", dispatched(message, origin));
}

/** API requests that sent back the device cookie, and how often it was set. */
export const cookieCounts = { set: 0, returned: 0 };

/** Sets a device cookie on the first API answer, as Discord does, and counts
 *  the requests that send it back. */
export function withDeviceCookie(req: Request, response: Response) {
  if (/(^|;\s*)__dcfduid=fake-device(;|$)/.test(req.headers.get("cookie") ?? "")) {
    cookieCounts.returned++;
    return response;
  }
  cookieCounts.set++;
  const headers = new Headers(response.headers);
  headers.append("set-cookie", "__dcfduid=fake-device; Max-Age=31536000; Path=/; HttpOnly");
  return new Response(response.body, { status: response.status, statusText: response.statusText, headers });
}

// Private test diagnostics: how much media the UI actually asks for.
export const mediaRequests = { avatars: 0, previews: 0 };

// The query of each request for a channel's messages, oldest first.
export const historyRequests: string[] = [];

// Each forward's channel and its X-Context-Properties, oldest first.
export const forwards: { target: string; context: string }[] = [];

// How many of the next forwards answer Unknown Message though the original
// is there, as Discord does at times.
export const forwardMisses = { left: 0 };
