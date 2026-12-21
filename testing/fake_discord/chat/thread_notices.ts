// Telling the gateway about a thread.
import { users } from "../base/users.ts";
import { post } from "./messages.ts";
import type { Thread } from "./threads.ts";
import { dispatch } from "../gateway/gateway.ts";
import { dispatched } from "./wire_message.ts";

/** A notice in a thread's channel that it started, as type 18. */
export function noticeThread(thread: Thread, origin: string) {
  const notice = post(thread.parent, users.alice, thread.name, Date.now(), { type: 18, notice: thread.id });
  dispatch("MESSAGE_CREATE", dispatched(notice, origin));
}
