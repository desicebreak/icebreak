// The seeded threads.
import "./history.ts";
import { ALICE } from "../base/config.ts";
import { users } from "../base/users.ts";
import { HISTORY_START, snowflake } from "../base/ids.ts";
import { nextId, post } from "../chat/messages.ts";
import { makeThread } from "../chat/threads.ts";
import { OLD_TOPICS } from "../chat/forum.ts";
import { welcome } from "./history.ts";

// "Plans", from Bob's welcome: its first message points back at it.
// It was opened again as the fake started, so it lists under #general for
// its three days, as a thread this quiet otherwise wouldn't.
export const plans = makeThread(welcome.id, "Plans", users.bob, HISTORY_START + 20_000, [users.bob.id, users.carol.id, ALICE], { archiveChanged: Date.now() });

post(plans.id, users.bob, "", HISTORY_START + 20_000, { type: 21, starter: welcome.id });

post(plans.id, users.bob, "Saturday works for me", HISTORY_START + 40_000);

export const plansRead = post(plans.id, users.carol, "Count me in", HISTORY_START + 50_000);

// "Book club", Carol's, which Alice isn't in, is one of #general's other
// active threads; "Surprise for Bob" is private, and hidden from her.
const bookClub = makeThread(nextId(HISTORY_START + 60_000), "Book club", users.carol, HISTORY_START + 60_000, [users.carol.id, users.bob.id]);

post(bookClub.id, users.carol, "First up: Piranesi", HISTORY_START + 61_000);

post(bookClub.id, users.bob, "Chapter 3 by Friday?", HISTORY_START + 62_000);

const surprise = makeThread(nextId(HISTORY_START + 63_000), "Surprise for Bob", users.carol, HISTORY_START + 63_000, [users.carol.id, users.dave.id], { type: 12 });

post(surprise.id, users.carol, "Cake or pie?", HISTORY_START + 64_000);

for (let index = 0; index < 30; index++) {
  const created = HISTORY_START - (index + 1) * 86_400_000;
  const owner = [users.bob, users.carol, users.dave][index % 3]!;
  const members = index % 4 === 0 ? [owner.id, ALICE] : [owner.id];
  const thread = makeThread(snowflake(created, 900), `${OLD_TOPICS[index % OLD_TOPICS.length]} ${index + 1}`, owner, created, members, { archived: true });
  post(thread.id, owner, `Wrapping up ${thread.name}`, created + 3_600_000, { id: snowflake(created + 3_600_000, 901) });
}
