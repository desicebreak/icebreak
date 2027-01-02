// Threads and what they send.
import { ALICE, FORUM, GENERAL, GUILD } from "../base/config.ts";
import { users, type User } from "../base/users.ts";
import { iso } from "../base/ids.ts";
import { json } from "../base/http.ts";
import { member } from "./members.ts";
import { addFile, contentType, imageSize, type File } from "./files.ts";
import { messages, nextId } from "./messages.ts";
import { dispatch } from "../gateway/gateway.ts";
import { uploads } from "../app/invites_events.ts";

// --- Threads ----------------------------------------------------------------

// Threads of "Server" by id, each with its messages in `messages`. One
// started from a message has that message's id.
export type Thread = {
  id: string; parent: string; name: string; owner: User; type: 10 | 11 | 12;
  archived: boolean; locked: boolean; created: number;
  /** Minutes of quiet that archive it, and when it was last archived or
   *  opened again, in Unix milliseconds. */
  autoArchive: number; archiveChanged: number;
  /** Who is in it, and since when, in Unix milliseconds. */
  members: Map<string, number>;
  /** A forum post's tags, by id, and whether it's pinned to the top. */
  tags?: string[]; pinned?: boolean;
  settings?: { flags: number; muted: boolean; mute_config: unknown };
};

export const threads = new Map<string, Thread>();

/** Alice's thread member, as a thread she's in carries it. */
export function wireThreadMember(thread: Thread) {
  return {
    id: thread.id, user_id: ALICE, join_timestamp: iso(thread.members.get(ALICE)!), flags: 1,
    muted: false, mute_config: null, ...thread.settings,
  };
}

/** A thread's channel object, with Alice's member when she's in it. */
export function wireThread(thread: Thread) {
  const list = messages.get(thread.id)!;
  // Discord doesn't count a thread's first message: the one it was started
  // from, or a forum post's own, whose id is the post's.
  const count = list.filter((message) => message.type !== 21 && message.id !== thread.id).length;
  return {
    id: thread.id, type: thread.type, guild_id: GUILD, parent_id: thread.parent, owner_id: thread.owner.id,
    name: thread.name, flags: thread.pinned ? 1 << 1 : 0, rate_limit_per_user: 0,
    ...(thread.parent === FORUM ? { applied_tags: thread.tags ?? [] } : {}),
    last_message_id: list.at(-1)?.id ?? null,
    message_count: count, total_message_sent: count, member_count: thread.members.size,
    member_ids_preview: [...thread.members.keys()].slice(0, 5),
    thread_metadata: {
      archived: thread.archived, auto_archive_duration: thread.autoArchive, archive_timestamp: iso(thread.archiveChanged),
      locked: thread.locked, create_timestamp: iso(thread.created),
    },
    ...(thread.members.has(ALICE) ? { member: wireThreadMember(thread) } : {}),
  };
}

/** Makes a thread, in #general unless it says otherwise. */
export function makeThread(
  id: string, name: string, owner: User, created: number, members: string[], extra: Partial<Thread> = {},
): Thread {
  const thread: Thread = {
    id, parent: GENERAL, name, owner, type: 11, archived: false, locked: false, created,
    autoArchive: 4320, archiveChanged: created,
    members: new Map(members.map((user) => [user, created])),
    ...extra,
  };
  threads.set(id, thread);
  messages.set(id, []);
  return thread;
}

/** Adds Alice to a thread she writes in, as Discord does, telling her. */
export function joinThread(thread: Thread) {
  if (thread.members.has(ALICE)) return;
  thread.members.set(ALICE, Date.now());
  dispatch("THREAD_MEMBERS_UPDATE", {
    id: thread.id, guild_id: GUILD, member_count: thread.members.size,
    added_members: [{ ...wireThreadMember(thread), member: member(users.alice), presence: null }],
    removed_member_ids: [],
  });
  dispatch("THREAD_CREATE", { ...wireThread(thread), newly_created: false });
}

/** Takes Alice out of a thread, telling her, as Discord does. */
export function leaveThread(thread: Thread) {
  if (!thread.members.delete(ALICE)) return;
  dispatch("THREAD_MEMBERS_UPDATE", {
    id: thread.id, guild_id: GUILD, member_count: thread.members.size,
    added_members: [], removed_member_ids: [ALICE],
  });
}

/** Whether Alice may see a thread: a private one only once she's in it. */
export const visibleThread = (thread: Thread) => thread.type !== 12 || thread.members.has(ALICE);

/** When a thread was last active: its newest message, else its start. */
export const threadActivity = (thread: Thread) => BigInt(messages.get(thread.id)!.at(-1)?.id ?? thread.id);

/** Discord's answer to a thread name that's empty or longer than 100. */
/** A message's `attachments` as the files uploaded for them, which leave
 *  the uploads; undefined if one wasn't uploaded. */
export function takeUploads(attachments: any[] | undefined, channel: string): File[] | undefined {
  const named = attachments ?? [];
  // Alt text is 1024 characters at most.
  if (named.some((file) => !uploads.get(file.uploaded_filename)?.data || [...(file.description ?? "")].length > 1024)) return undefined;
  return named.map(({ uploaded_filename: name, description }) => {
    const upload = uploads.get(name)!;
    uploads.delete(name);
    return addFile({
      id: nextId(Date.now()),
      channel,
      filename: upload.filename,
      contentType: contentType(upload.filename),
      data: upload.data!,
      description,
      ...imageSize(upload.data!),
    });
  });
}

export function threadNameError(name: unknown): Response | undefined {
  const length = typeof name === "string" ? [...name.trim()].length : 0;
  if (length >= 1 && length <= 100) return undefined;
  return json({
    message: "Invalid Form Body", code: 50035,
    errors: { name: { _errors: [{ code: "BASE_TYPE_BAD_LENGTH", message: "Must be between 1 and 100 in length." }] } },
  }, 400);
}

/** Tells Alice of a thread she started: THREAD_CREATE, then her joining it. */
export function announceThread(thread: Thread) {
  const { member: _member, ...wire } = wireThread(thread) as Record<string, unknown>;
  dispatch("THREAD_CREATE", { ...wire, newly_created: true });
  dispatch("THREAD_MEMBERS_UPDATE", {
    id: thread.id, guild_id: GUILD, member_count: thread.members.size,
    member_ids_preview: [...thread.members.keys()].slice(0, 5),
    added_members: [{ ...wireThreadMember(thread), member: member(users.alice), presence: null }],
    removed_member_ids: [],
  });
}
