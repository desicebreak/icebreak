// The seeded history of #general, the extra rooms, the filler people and the DMs.
import "./members.ts";
import { ALICE, args, DM_BOB, GENERAL, REQUEST_ERIN, SPAM_FRANK, WEEKEND } from "../base/config.ts";
import { relationships, strangers, userById, users, type User } from "../base/users.ts";
import { HISTORY_START, snowflake } from "../base/ids.ts";
import { png, sunset } from "../base/images.ts";
import { addFile, type File } from "../chat/files.ts";
import { messages, post, privates, type Message } from "../chat/messages.ts";
import {
  DM_START,
  extra,
  imageEvery,
  nameStyleSample,
  ROOM_HISTORY,
  sample,
} from "../chat/history_inputs.ts";

// The Matrix fixture's conversation, then its extra history.
const sunsetFile = addFile({
  id: snowflake(HISTORY_START + 60_000, 1),
  channel: GENERAL,
  filename: "sunset.png",
  contentType: "image/png",
  data: sunset(800, 500),
  width: 800,
  height: 500,
  draw: sunset,
});

const notesFile = addFile({
  id: snowflake(HISTORY_START + 120_000, 1),
  channel: GENERAL,
  filename: "trip-notes.txt",
  contentType: "text/plain; charset=utf-8",
  data: new TextEncoder().encode("Bring snacks."),
});

export const welcome = post(
  GENERAL,
  users.bob,
  "Welcome to **Icebreak**, with `code` and a [link](https://example.org)",
  HISTORY_START,
);

welcome.reactions.push({ name: "👍", id: null, users: new Set([users.carol.id, ALICE]) });

post(GENERAL, users.bob, "", HISTORY_START + 60_000, { files: [sunsetFile] });

post(GENERAL, users.bob, "", HISTORY_START + 120_000, { files: [notesFile] });

post(GENERAL, users.bob, "The welcome has the plan", HISTORY_START + 180_000, {
  reply: welcome.id,
});

for (let index = 0; index < extra; index++) {
  const ms = HISTORY_START + (4 + index) * 60_000;
  const files: File[] = [];
  if (imageEvery > 0 && index % imageEvery === 0) {
    const shade = [(index * 37) % 200, (index * 71) % 200, 160];
    const draw = (w: number, h: number) =>
      png(w, h, (x, y) => [shade[0]! + Math.floor((55 * x) / w), shade[1]! + Math.floor((55 * y) / h), shade[2]!, 255]);
    files.push(addFile({ id: snowflake(ms, 1), channel: GENERAL, filename: `photo-${index}.png`, contentType: "image/png", data: draw(480, 320), width: 480, height: 320, draw }));
  }
  // The oldest of the latest page is a boost, which Icebreak doesn't show but
  // which still counts toward the page.
  if (index === extra - 50) post(GENERAL, users.bob, "", ms, { type: 8 });
  else if (index < extra - 1) post(GENERAL, users.bob, sample(index), ms, { files });
  else {
    // The newest has reactions from everyone, more than a tooltip names.
    const newest = post(GENERAL, users.bob, sample(index), ms, { files });
    const everyone = [ALICE, users.bob.id, users.carol.id, users.dave.id];
    newest.reactions.push(
      { name: "🎉", id: null, users: new Set(everyone) },
      { name: "😂", id: null, users: new Set([users.bob.id, users.dave.id]) },
      { name: "❤️", id: null, users: new Set([users.carol.id]) },
    );
  }
}

// The channels of `--channels`, written by the people of `--authors`.
const authors: User[] = Array.from({ length: Number(args.authors) }, (_, n) => ({
  id: (1_700_000_000_000_000_000n + BigInt(n)).toString(),
  username: `writer${n}`,
  global_name: `Writer ${n}`,
  avatar: `w${n}`,
  ...(args["name-styles"] ? nameStyleSample(n) : {}),
}));

for (const author of authors) userById.set(author.id, author);

export const rooms = Array.from({ length: Number(args.channels) }, (_, n) => {
  const id = (1_400_000_000_000_010_000n + BigInt(n)).toString();
  messages.set(id, []);
  for (let index = 0; index < ROOM_HISTORY; index++) {
    const ms = HISTORY_START + (n * ROOM_HISTORY + index) * 1000;
    const author = authors.length ? authors[(n * 7 + index) % authors.length]! : users.bob;
    const files: File[] = [];
    if (index % 3 === 0) {
      const shade = [(n * 53 + index * 11) % 200, (n * 29 + index * 37) % 200, 120];
      const draw = (w: number, h: number) =>
        png(w, h, (x, y) => [shade[0]! + Math.floor((55 * x) / w), shade[1]! + Math.floor((55 * y) / h), shade[2]!, 255]);
      let data: Uint8Array | undefined;
      files.push(addFile({
        id: snowflake(ms, 1),
        channel: id,
        filename: `room-${n + 1}-${index}.png`,
        contentType: "image/png",
        get data() {
          return (data ??= draw(480, 320));
        },
        width: 480,
        height: 320,
        draw,
      }));
    }
    post(id, author, `room-${n + 1} message ${index}: ${sample(index)}`, ms, { files });
  }
  return id;
});

export const burstAuthors: User[] = Array.from({ length: 40 }, (_, n) => ({
  id: (1_810_000_000_000_000_000n + BigInt(n)).toString(),
  username: `burst${n}`,
  global_name: `Burst ${n}`,
  avatar: `b${n}`,
}));

for (const author of burstAuthors) userById.set(author.id, author);

// The extra DMs of `--dms`, older than the fixture's.
export const fillerPeople: User[] = [];

for (let n = 0; n < Number(args.dms); n++) {
  const user = { id: (1_600_000_000_000_000_000n + BigInt(n)).toString(), username: `person${n}`, global_name: `Person ${n}`, avatar: `p${n}` };
  fillerPeople.push(user);
  userById.set(user.id, user);
  if (n % 2 === 0) relationships.set(user.id, 1);
  const channel = (1_390_000_000_000_000_000n + BigInt(n)).toString();
  messages.set(channel, []);
  privates.set(channel, { type: 1, recipients: [user] });
  post(channel, user, `Hi from ${user.global_name}`, HISTORY_START + n * 1000);
}

privates.set(DM_BOB, { type: 1, recipients: [users.bob] });

privates.set(WEEKEND, { type: 3, recipients: [users.bob, users.carol], name: "Weekend plans" });

const hike = post(WEEKEND, users.carol, "Hike on Saturday?", DM_START);

post(WEEKEND, users.bob, "I'm in", DM_START + 60_000);

const tripNotes = post(DM_BOB, users.bob, "Did you see the trip notes?", DM_START + 120_000);

// Pinned messages by channel, the latest pinned first.
export const pins = new Map<string, { message: Message; at: number }[]>([
  [GENERAL, [{ message: welcome, at: HISTORY_START + 200_000 }]],
  [DM_BOB, [{ message: tripNotes, at: DM_START + 130_000 }]],
  [WEEKEND, [{ message: hike, at: DM_START + 10_000 }]],
]);

export const readBob = post(DM_BOB, users.alice, "Yes, bringing snacks", DM_START + 180_000);

post(DM_BOB, users.bob, "Great", DM_START + 240_000);

post(DM_BOB, users.bob, "See you at nine", DM_START + 300_000);

privates.set(REQUEST_ERIN, { type: 1, recipients: [strangers.erin!], request: true });

privates.set(SPAM_FRANK, { type: 1, recipients: [strangers.frank!], request: true, spam: true });

post(SPAM_FRANK, strangers.frank!, "Claim your free Nitro at nitro-gift.example", DM_START + 360_000);

post(REQUEST_ERIN, strangers.erin!, "Hi Alice, Bob gave me your name. Can I ask about the trip?", DM_START + 420_000);
