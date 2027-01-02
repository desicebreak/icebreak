// The member list, and the activity feed.
import { GUILD, MODS } from "../base/config.ts";
import { users, type User } from "../base/users.ts";
import { bit, EVERYONE, iso, snowflake } from "../base/ids.ts";
import { member, memberRoles, removed } from "../chat/members.ts";
import { dispatch } from "../gateway/gateway.ts";
import { FACTORIO, fakeStarted, presences } from "./presence.ts";
import { guildChannels } from "./channel_list.ts";
import { listed } from "../seed/member_list.ts";

// The member list's Activity feed, as /content-inventory/users/@me answers:
// Bob and Carol now, Dave's game earlier, this week's top ones, then what no
// panel here shows: someone in no server, and a custom status.
export const feedFetches: (string | null)[] = [];

export function feedEntries(origin: string) {
  const entry = (
    author: { id: string },
    content_type: number,
    at: number,
    extra: Record<string, unknown>,
    traits: Record<string, unknown>[] = [],
  ) => ({
    id: snowflake(at),
    author_id: author.id,
    author_type: 1,
    content_type,
    traits,
    extra,
    participants: [author.id],
    expires_at: iso(at + 24 * 60 * 60_000),
  });
  const live = [{ type: 3, is_live: true }];
  return [
    entry(users.bob, 1, fakeStarted - 42 * 60_000, { game_name: "Factorio", application_id: FACTORIO }, live),
    entry(
      users.carol,
      5,
      fakeStarted - 80_000,
      {
        entries: [{
          media: {
            title: "Weightless",
            image_url: `${origin}/spotify/ab67616d0000b273fake`,
            artists: [{ name: "Marconi Union" }],
          },
        }],
      },
      live,
    ),
    entry(users.dave, 1, fakeStarted - 3 * 60 * 60_000, { game_name: "Celeste", application_id: FACTORIO }, [
      { type: 8, streak_count_days: 5 },
    ]),
    entry(users.bob, 3, fakeStarted - 2 * 24 * 60 * 60_000, { game_name: "Factorio", application_id: FACTORIO }, [
      { type: 4, range: 1 },
      { type: 2, duration_seconds: 13 * 3600 },
    ]),
    entry(users.carol, 6, fakeStarted - 24 * 60 * 60_000, { artist: { name: "Marconi Union" }, media: {} }, [
      { type: 12, count: 31 },
    ]),
    entry({ id: "1400000000000000999" }, 1, fakeStarted - 60_000, { game_name: "Nobody's game" }, live),
    entry(users.bob, 7, fakeStarted - 60_000, {}),
  ];
}

// The member list of a channel everyone reads, as Discord groups it: Bob under
// the hoisted Mods role, then who is online, then Dave, who isn't.
/** A channel's member list id, as Discord's client works it out: everyone
 *  when @everyone sees it and no overwrite hides it, else a hash of the
 *  overwrites that allow or deny seeing it. */
export function listId(channelId: string): string {
  const view = BigInt(bit(10));
  const overwrites = (guildChannels().find((channel) => channel.id === channelId)?.permission_overwrites ??
    []) as { id: string; allow: string; deny: string }[];
  if (BigInt(EVERYONE) & view && !overwrites.some((overwrite) => BigInt(overwrite.deny) & view)) return "everyone";
  const readers = overwrites.flatMap((overwrite) =>
    BigInt(overwrite.allow) & view ? [`allow:${overwrite.id}`] : BigInt(overwrite.deny) & view ? [`deny:${overwrite.id}`] : [],
  );
  return String(Bun.hash.murmur32v3(readers.sort().join(","), 0));
}

export function memberList(id = "everyone") {
  const offline = (user: User) => presences[user.id]!.status === "offline";
  const present = [...Object.values(users), ...listed].filter((user) => !removed.has(user.id));
  const mods = present.filter((user) => memberRoles.get(user.id)?.includes(MODS));
  const others = present.filter((user) => !mods.includes(user));
  const row = (user: User) => ({
    member: {
      ...member(user),
      presence: { user: { id: user.id }, client_status: {}, ...presences[user.id] },
    },
  });
  // Discord lists only groups with someone in them, each a heading row and
  // then its members' rows.
  const grouped = [
    { id: MODS, people: mods },
    { id: "online", people: others.filter((user) => !offline(user)) },
    { id: "offline", people: others.filter(offline) },
  ].filter((group) => group.people.length > 0);
  const groups = grouped.map((group) => ({ id: group.id, count: group.people.length }));
  const items = grouped.flatMap((group, at) => [{ group: groups[at]! }, ...group.people.map(row)]);
  return {
    guild_id: GUILD,
    id,
    member_count: present.length,
    online_count: present.filter((user) => !offline(user)).length,
    groups,
    ops: [{ op: "SYNC", range: [0, 99], items }],
  };
}

/** Makes a change to the members, which dispatches its own events, then
 *  tells subscribers how the member list's rows changed, as Discord does:
 *  the rows that went, the rows that came, and those that changed in place. */
export function changeMembers(change: () => void) {
  const rows = (list: ReturnType<typeof memberList>) => list.ops[0]!.items as any[];
  const before = rows(memberList());
  change();
  const list = memberList();
  const ops = listOps(before, rows(list));
  if (ops.length > 0) dispatch("GUILD_MEMBER_LIST_UPDATE", { ...list, ops });
}

/** DELETE, INSERT and UPDATE operations that turn the rows `before` into
 *  `after`: those outside their longest common run of rows go and come. */
function listOps(before: any[], after: any[]) {
  const key = (item: any) => (item.group ? `group:${item.group.id}` : `member:${item.member.user.id}`);
  const [a, b] = [before.map(key), after.map(key)];
  const common = Array.from({ length: a.length + 1 }, () => new Array<number>(b.length + 1).fill(0));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      common[i]![j] = a[i] === b[j] ? common[i + 1]![j + 1]! + 1 : Math.max(common[i + 1]![j]!, common[i]![j + 1]!);
    }
  }
  const kept: [number, number][] = [];
  for (let i = 0, j = 0; i < a.length && j < b.length; ) {
    if (a[i] === b[j]) kept.push([i++, j++]);
    else if (common[i + 1]![j]! >= common[i]![j + 1]!) i++;
    else j++;
  }
  const ops: any[] = [];
  for (let i = a.length - 1; i >= 0; i--) if (!kept.some(([k]) => k === i)) ops.push({ op: "DELETE", index: i });
  for (let j = 0; j < b.length; j++) if (!kept.some(([, k]) => k === j)) ops.push({ op: "INSERT", index: j, item: after[j] });
  for (const [i, j] of kept) {
    if (JSON.stringify(before[i]) !== JSON.stringify(after[j])) ops.push({ op: "UPDATE", index: j, item: after[j] });
  }
  return ops;
}

/** Tells everyone a member of "Server" changed. */
export function memberUpdated(user: User) {
  dispatch("GUILD_MEMBER_UPDATE", { guild_id: GUILD, ...member(user), user_id: undefined });
}
