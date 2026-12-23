// Which channels Alice has read, from the history above.
import "./forum.ts";
import { args, DM_BOB, FORUM, GENERAL, REQUEST_ERIN, SPAM_FRANK } from "../base/config.ts";
import { messages } from "../chat/messages.ts";
import { readBob } from "./history.ts";
import { plans, plansRead } from "./threads.ts";
import { darkTheme, darkThemeRead, gifCrash } from "./forum.ts";

type Read = { last: string; mentions: number };

// As on Discord, each change raises the version READY carries, and an app that
// says which version it holds gets only what changed since.
class ReadStates extends Map<string, Read> {
  version = 1;
  #changed = new Map<string, number>();

  override set(channel: string, read: Read) {
    this.#changed.set(channel, ++this.version);
    return super.set(channel, read);
  }

  since(version: number): [string, Read][] {
    return [...this].filter(([channel]) => (this.#changed.get(channel) ?? 1) > version);
  }

  /** What is held now is version 1. */
  seeded() {
    this.version = 1;
    this.#changed.clear();
    return this;
  }
}

// Alice has read all but the last `--unread` messages of the fixture, and Bob's
// last two in their DM, which count as mentions as in Discord.
export const general = messages.get(GENERAL)!;

export const readStates = new ReadStates();
for (const [channel, read] of [
  [GENERAL, { last: general[Math.max(0, general.length - 1 - Number(args.unread))]!.id, mentions: 0 }],
  [DM_BOB, { last: readBob.id, mentions: 2 }],
  [plans.id, { last: plansRead.id, mentions: 0 }],
  // Alice read #ideas before Bob's newest post, and Carol's post she's in.
  [FORUM, { last: gifCrash.id, mentions: 0 }],
  [darkTheme.id, { last: darkThemeRead.id, mentions: 0 }],
  [REQUEST_ERIN, { last: readBob.id, mentions: 1 }],
  [SPAM_FRANK, { last: readBob.id, mentions: 1 }],
] as [string, Read][]) readStates.set(channel, read);
readStates.seeded();
