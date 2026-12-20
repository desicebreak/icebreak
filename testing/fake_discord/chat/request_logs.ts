// What tests ask the fake about: requests it logged, connections and OAuth tokens.

/** Each POST /channels/{id}/post-data's ids, as GET /_control/post-data lists them. */
export const postDataRequests: string[][] = [];

/** Each page of reactors asked for, as GET /_control/reactor-pages lists them:
 *  the message, the emoji and the query. */
export const reactorPages: string[] = [];

/** Alice's votes, oldest first: the poll's message id and the answers. */
export const pollVotes: string[] = [];

/** The polls Alice posted, as she sent them, as GET /_control/polls lists them. */
export const polls: unknown[] = [];

/** Each reaction a moderator removed, as GET /_control/reactor-removals lists
 *  them: the message, the emoji and the user. */
export const reactorRemovals: string[] = [];

/** Each search of a channel's threads, as GET /_control/thread-searches lists them. */
export const threadSearches: string[] = [];

/** Alice's linked accounts, as Settings' Connected Apps lists them: no
 * Spotify, which would set Icebreak following its player. */
export const connections: any[] = [
  { id: "alice-gh", type: "github", name: "alice", verified: true, visibility: 0, show_activity: false, friend_sync: false, revoked: false, two_way_link: false, metadata_visibility: 0, integrations: [] },
  { id: "76561198000000001", type: "steam", name: "alice_plays", verified: true, visibility: 1, show_activity: true, friend_sync: false, revoked: false, two_way_link: false, metadata_visibility: 0, integrations: [] },
];

/** The apps Alice authorized: Bloxlink, on 22 November 2026. */
export const oauthTokens: any[] = [
  { id: String((1795305600000n - 1420070400000n) << 22n), scopes: ["identify", "guilds"], application: { id: "1400000000000000300", name: "Bloxlink", description: "Roblox verification.", icon: null, privacy_policy_url: "https://blox.link/privacy", flags: 0 } },
];

/** Changes to Alice's connections and authorized apps, as GET /_control/connection-changes lists them. */
export const connectionChanges: unknown[] = [];

/** Onboarding responses submitted by Alice, as GET /_control/onboarding-responses lists them. */
export const onboardingResponses: unknown[] = [];

/** Membership verification forms submitted by Alice, as GET /_control/member-verifications lists them. */
export const memberVerifications: unknown[] = [];

/** Each time Alice joined or left a thread, as GET /_control/thread-members
 *  lists them: the method, then the `location` Discord's client sends. */
export const threadMemberRequests: string[] = [];

/** Each thread Alice started: the channel, the message, if any, and the body
 *  she sent, as GET /_control/thread-creates lists them. */
export const threadCreates: Record<string, unknown>[] = [];
