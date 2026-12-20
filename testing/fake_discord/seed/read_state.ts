// Which channels Alice has read, from the history above.
import "./forum.ts";
import { args, DM_BOB, FORUM, GENERAL, REQUEST_ERIN, SPAM_FRANK } from "../base/config.ts";
import { messages } from "../chat/messages.ts";
import { readBob } from "./history.ts";
import { plans, plansRead } from "./threads.ts";
import { darkTheme, darkThemeRead, gifCrash } from "./forum.ts";

// Alice has read all but the last `--unread` messages of the fixture, and Bob's
// last two in their DM, which count as mentions as in Discord.
export const general = messages.get(GENERAL)!;

export const readStates = new Map<string, { last: string; mentions: number }>([
  [GENERAL, { last: general[Math.max(0, general.length - 1 - Number(args.unread))]!.id, mentions: 0 }],
  [DM_BOB, { last: readBob.id, mentions: 2 }],
  [plans.id, { last: plansRead.id, mentions: 0 }],
  // Alice read #ideas before Bob's newest post, and Carol's post she's in.
  [FORUM, { last: gifCrash.id, mentions: 0 }],
  [darkTheme.id, { last: darkThemeRead.id, mentions: 0 }],
  [REQUEST_ERIN, { last: readBob.id, mentions: 1 }],
  [SPAM_FRANK, { last: readBob.id, mentions: 1 }],
]);
