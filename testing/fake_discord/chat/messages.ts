// Messages, DMs and groups, polls, and the state they live in.
import {
  ALICE,
  CREATE_ROOM,
  DM_BOB,
  FORUM,
  GENERAL,
  GUILD,
  LOUNGE,
  REQUEST_ERIN,
  SPAM_FRANK,
  WEEKEND,
  world,
} from "../base/config.ts";
import type { User } from "../base/users.ts";
import { iso, snowflake, timeOf } from "../base/ids.ts";
import { wireUser } from "../base/looks.ts";
import type { File } from "./files.ts";
import { fillerChannels } from "../guild/fillers.ts";

// --- Messages ---------------------------------------------------------------

type Reaction = { name: string; id: string | null; users: Set<string> };

export type Poll = {
  question: string;
  answers: { id: number; text: string; emoji?: { id: string | null; name: string } }[];
  /** When it closes, in Unix milliseconds. */
  expiry: number;
  multiselect: boolean;
  /** Who voted for each answer, by answer id. */
  votes: Map<number, Set<string>>;
  finalized: boolean;
};

export type Message = {
  id: string;
  channel: string;
  author: User;
  webhook?: boolean;
  content: string;
  type: number;
  nonce?: string;
  reply?: string;
  /** Sent without `referenced_message`: Discord didn't look its original up. */
  unlooked?: boolean;
  files: File[];
  reactions: Reaction[];
  edited?: number;
  /** Its embeds, given the server's address for their pictures. */
  embeds?: (origin: string) => unknown[];
  /** Its components, given the same; see /_control/components. */
  components?: (origin: string) => unknown[];
  /** Message flags it's sent with, such as IS_COMPONENTS_V2. */
  flags?: number;
  /** A DM call's message: who took part, and when it ended. */
  call?: { participants: Set<string>; ended?: number };
  stickers?: { id: string; name: string; format_type: number }[];
  /** A thread's first message: the message in its channel it was started from. */
  starter?: string;
  /** A notice that a thread was made: the thread. */
  notice?: string;
  /** Explicit mentioned users (e.g. RECIPIENT_ADD / RECIPIENT_REMOVE notices). */
  mentions?: User[];
  /** A forward: the message it carries a copy of, which its own content,
   * files and embeds are empty for. */
  forward?: string;
  poll?: Poll;
  /** A closed poll's notice (type 46): the poll's message. */
  pollResult?: string;
  /** A pin's notice (type 6): the message pinned. */
  pinned?: string;
  /** An app's answer to a command (type 20, or 23 for a context-menu one):
   *  the interaction, the command's name, type and application, and what a
   *  context-menu command ran on, sent as `interaction_metadata`. */
  interaction?: { id: string; name: string; application: string; type?: number; targetUser?: string; targetMessage?: string };
};

export const messages = new Map<string, Message[]>([
  [GENERAL, []],
  [FORUM, []],
  [LOUNGE, []],
  [CREATE_ROOM, []],
  [DM_BOB, []],
  [WEEKEND, []],
  [REQUEST_ERIN, []],
  [SPAM_FRANK, []],
]);

// DMs and group DMs by channel id, with everyone in them besides Alice.
export type Private = { type: 1 | 3; recipients: User[]; name?: string; icon?: string | null; owner?: string; request?: boolean; spam?: boolean };

export const privates = new Map<string, Private>();

export const byId = new Map<string, Message>();

export let lastId = 0n;
export function setLastId<T extends typeof lastId>(value: T): T {
  lastId = value;
  return value;
}

export function nextId(ms: number): string {
  let id = BigInt(snowflake(ms));
  if (id <= lastId) id = lastId + 1n;
  lastId = id;
  return id.toString();
}

export function post(
  channel: string,
  author: User,
  content: string,
  ms: number,
  extra: Partial<Message> = {},
): Message {
  const message: Message = {
    id: nextId(ms),
    channel,
    author,
    content,
    type: extra.reply ? 19 : 0,
    files: [],
    reactions: [],
    ...extra,
  };
  messages.get(channel)!.push(message);
  byId.set(message.id, message);
  return message;
}

/** A poll as a message carries it, with Alice's votes as hers. */
export function wirePoll(poll: Poll): Record<string, unknown> {
  return {
    question: { text: poll.question },
    answers: poll.answers.map((answer) => ({
      answer_id: answer.id,
      poll_media: { text: answer.text, ...(answer.emoji ? { emoji: answer.emoji } : {}) },
    })),
    expiry: iso(poll.expiry),
    allow_multiselect: poll.multiselect,
    layout_type: 1,
    results: {
      is_finalized: poll.finalized,
      answer_counts: poll.answers
        .filter((answer) => (poll.votes.get(answer.id)?.size ?? 0) > 0)
        .map((answer) => ({
          id: answer.id,
          count: poll.votes.get(answer.id)!.size,
          me_voted: poll.votes.get(answer.id)!.has(ALICE),
        })),
    },
  };
}

/** The fields of a closed poll's notice's embed, as strings, the winner's
 *  left out when there's no one answer with the most votes. */
export function pollResultFields(poll: Poll): { name: string; value: string; inline: boolean }[] {
  const count = (id: number) => poll.votes.get(id)?.size ?? 0;
  const total = poll.answers.reduce((sum, answer) => sum + count(answer.id), 0);
  const most = Math.max(0, ...poll.answers.map((answer) => count(answer.id)));
  const leaders = poll.answers.filter((answer) => most > 0 && count(answer.id) === most);
  const fields: [string, string][] = [["poll_question_text", poll.question], ["total_votes", String(total)]];
  if (leaders.length === 1) {
    const winner = leaders[0]!;
    fields.push(["victor_answer_votes", String(most)], ["victor_answer_id", String(winner.id)], ["victor_answer_text", winner.text]);
    if (winner.emoji) {
      if (winner.emoji.id) fields.push(["victor_answer_emoji_id", winner.emoji.id]);
      fields.push(["victor_answer_emoji_name", winner.emoji.name], ["victor_answer_emoji_animated", "false"]);
    }
  }
  return fields.map(([name, value]) => ({ name, value, inline: false }));
}

/** The server of a channel as events carry it; DMs have none. */
export function guildOf(channel: string): { guild_id?: string } {
  return privates.has(channel) ? {} : { guild_id: fillerChannels.get(channel) ?? world?.channelGuild.get(channel)?.id ?? GUILD };
}

/** A DM or group DM as READY lists it, with user ids, or as an event carries it. */
export function wirePrivate(id: string, channel: Private, users: "ids" | "objects") {
  return {
    id,
    type: channel.type,
    last_message_id: messages.get(id)!.at(-1)?.id ?? null,
    flags: 0,
    ...(channel.type === 3 ? { name: channel.name ?? null, icon: channel.icon ?? null, owner_id: channel.owner ?? channel.recipients[0]?.id ?? ALICE } : {}),
    ...(channel.request
      ? { is_message_request: true, is_message_request_timestamp: iso(timeOf(messages.get(id)![0]!.id)), is_spam: !!channel.spam }
      : {}),
    ...(users === "ids"
      ? { recipient_ids: channel.recipients.map((user) => user.id) }
      : { recipients: channel.recipients.map(wireUser) }),
  };
}
