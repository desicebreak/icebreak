// The seeded forum posts.
import "./threads.ts";
import { ALICE, EMOJI_TALK } from "../base/config.ts";
import { users } from "../base/users.ts";
import { HISTORY_START, snowflake } from "../base/ids.ts";
import { addFile } from "../chat/files.ts";
import { byId, post } from "../chat/messages.ts";
import { BUG, DONE, FEATURE, makePost, QUESTION, screenshotDraw } from "../chat/forum.ts";

// #ideas's posts: Bob's welcome, pinned; Carol's, which Alice is in, with
// reactions and replies; Dave's, with a screenshot and two tags; Bob's
// newest, made after Alice last read the forum, which she never opened;
// and older, archived ones.
const forumWelcome = makePost("Welcome to #ideas", users.bob, HISTORY_START + 1_000, "Read the guidelines before posting.", { pinned: true });

export const darkTheme = makePost("Dark theme for the sidebar", users.carol, HISTORY_START + 2_000, "The sidebar could follow the system theme.", { tags: [FEATURE] });

byId.get(darkTheme.id)!.reactions.push(
  { name: "👍", id: null, users: new Set([users.bob.id, users.dave.id, ALICE]) },
  { name: "talk", id: EMOJI_TALK, users: new Set([users.bob.id]) },
);

darkTheme.members.set(ALICE, HISTORY_START + 2_500);

post(darkTheme.id, users.bob, "Yes please", HISTORY_START + 3_000);

export const darkThemeRead = post(darkTheme.id, users.dave, "Same", HISTORY_START + 4_000);

export const gifCrash = makePost("Crash when pasting a GIF", users.dave, HISTORY_START + 5_000, "Pasting a GIF from the browser closes the app.", { tags: [BUG, QUESTION] });

byId.get(gifCrash.id)!.files.push(addFile({
  id: snowflake(HISTORY_START + 5_000, 7), channel: gifCrash.id, filename: "crash.png", contentType: "image/png",
  data: screenshotDraw(400, 300), width: 400, height: 300, draw: screenshotDraw,
}));

post(gifCrash.id, users.carol, "Can't reproduce on Linux", HISTORY_START + 6_000);

const shortcuts = makePost("Keyboard shortcut list?", users.bob, HISTORY_START + 7_000, "Is there a list of the shortcuts somewhere?", { tags: [QUESTION] });

for (let index = 0; index < 3; index++) {
  const created = HISTORY_START - (index + 1) * 86_400_000;
  // Dated ids, as the counter has moved past these days.
  makePost(`Old idea ${index + 1}`, users.carol, created, `Idea ${index + 1}, done long ago.`, { tags: [DONE, FEATURE], archived: true }, snowflake(created, 960));
}
