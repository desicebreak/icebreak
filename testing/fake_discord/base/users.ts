// The fixture's people, their friendships and notes.
import { ALICE, nameplateSkus, PROFILE_EFFECT } from "./config.ts";
import { JOINED_AT } from "./ids.ts";

// Dave has no avatar, so he gets a default one; Carol set another for the server.
export type User = {
  id: string; username: string; global_name: string | null; avatar: string | null; bot?: boolean;
  /** The SKU of the avatar decoration they wear, and their nameplate. */
  decoration?: string;
  nameplate?: { sku: string; palette: string };
  /** `display_name_styles`: Discord's font and effect ids, and RGB colours. */
  style?: { font: number; effect: number; colors: number[] };
  /** The SKU of the profile effect they equip, which GET
   *  /collectibles-products/{sku} describes. */
  effect?: string;
};

export const users: Record<string, User> = {
  alice: {
    id: ALICE, username: "alice", global_name: "Alice", avatar: "alice1", decoration: "1500000000000000003",
    nameplate: { sku: "1500000000000000004", palette: "bubble_gum" },
  },
  // Bob, who has a DM, wears both, as Alice's card does; Carol a nameplate.
  bob: {
    id: "1400000000000000002", username: "bob", global_name: "Bob", avatar: "bob1", decoration: "1500000000000000001",
    effect: PROFILE_EFFECT,
    nameplate: { sku: "1500000000000000006", palette: "sky" },
  },
  carol: {
    id: "1400000000000000003", username: "carol", global_name: "Carol", avatar: "carol1",
    nameplate: { sku: "1500000000000000002", palette: "violet" },
    style: { font: 3, effect: 2, colors: [0xff7eb3, 0x7a5cff] },
  },
  dave: { id: "1400000000000000004", username: "dave", global_name: "Dave", avatar: null },
};

// People Alice shares no server with, who wrote to her anyway.
export const strangers: Record<string, User> = {
  erin: { id: "1400000000000000005", username: "erin", global_name: "Erin", avatar: "erin1" },
  frank: { id: "1400000000000000006", username: "frank_deals", global_name: "Free Nitro", avatar: null },
};

for (const user of Object.values(users)) if (user.nameplate) nameplateSkus.add(user.nameplate.sku);

export const userById = new Map([...Object.values(users), ...Object.values(strangers)].map((user) => [user.id, user]));

// Alice's relationships by user id: Bob and Carol are friends (1), and Erin
// sent her a friend request (3). Erin shares no friend and no small server with
// Alice, so Discord counts her request a stranger's (`stranger_request`), and
// takes it only once the client confirms it. Alice's own requests are outgoing
// (4); Dave accepts hers after FRIEND_ACCEPT_MS, and nobody else answers.
export const relationships = new Map<string, number>([
  [users.bob.id, 1],
  [users.carol.id, 1],
  [strangers.erin!.id, 3],
]);

export const strangerRequests = new Set<string>([strangers.erin!.id]);

export const FRIEND_ACCEPT_MS = 2000;

// Whom Alice ignores, the nicknames she gave friends and her notes, by user id.
export const ignored = new Set<string>();

export const nicknames = new Map<string, string>();

export const notes = new Map<string, string>();

export let noteReads = 0;
export function setNoteReads<T extends typeof noteReads>(value: T): T {
  noteReads = value;
  return value;
}

export const wireRelationship = (id: string, type: number) => ({
  id, type, nickname: nicknames.get(id) ?? null, user_id: id, since: JOINED_AT, user_ignored: ignored.has(id),
  stranger_request: strangerRequests.has(id),
});
