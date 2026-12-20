// The forum's tags and posts.
import { EMOJI_TALK, FORUM } from "../base/config.ts";
import type { User } from "../base/users.ts";
import { png } from "../base/images.ts";
import { nextId, post } from "./messages.ts";
import { makeThread, type Thread } from "./threads.ts";

// #general's older threads, archived, one a day back from the fixture's
// start, more than a page of them: Alice is in every fourth.
export const OLD_TOPICS = ["Game night", "Movie picks", "Lunch spots", "Bug hunt", "Road trip", "Playlist"];

// #ideas's tags, one moderated with a custom emoji.
export const FORUM_TAGS = [
  { id: "1400000000000000140", name: "Feature", moderated: false, emoji_id: null, emoji_name: "🚀" },
  { id: "1400000000000000141", name: "Bug", moderated: false, emoji_id: null, emoji_name: "🐛" },
  { id: "1400000000000000142", name: "Question", moderated: false, emoji_id: null, emoji_name: "❓" },
  { id: "1400000000000000143", name: "Done", moderated: true, emoji_id: EMOJI_TALK, emoji_name: null },
];

export const [FEATURE, BUG, QUESTION, DONE] = FORUM_TAGS.map((tag) => tag.id) as [string, string, string, string];

/** Whether #ideas requires a post to take a tag. */
export let forumRequiresTag = false;
export function setForumRequiresTag<T extends typeof forumRequiresTag>(value: T): T {
  forumRequiresTag = value;
  return value;
}

/** Starts a post in #ideas: a thread with its first message, whose id is
 *  the post's, as Discord makes one. */
export function makePost(name: string, owner: User, created: number, content: string, extra: Partial<Thread> = {}, id = nextId(created)): Thread {
  const thread = makeThread(id, name, owner, created, [owner.id], { parent: FORUM, ...extra });
  post(id, owner, content, created, { id });
  return thread;
}

export const screenshotDraw = (w: number, h: number) =>
  png(w, h, (x, y) => [40 + Math.floor((120 * x) / w), 60, 90 + Math.floor((100 * y) / h), 255]);
