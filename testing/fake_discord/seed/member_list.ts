// The people of `--members` in Server's member list.
import "./fillers.ts";
import { args, MODS } from "../base/config.ts";
import { userById, type User } from "../base/users.ts";
import { memberRoles } from "../chat/members.ts";
import { serverRoles } from "../guild/permissions.ts";
import { presences } from "../guild/presence.ts";
import { lookPresence, lookProfiles, memberLook } from "../guild/member_looks.ts";

// The people of `--members`, in Server's member list alone.
export const listed: User[] = Array.from({ length: Number(args.members) }, (_, n) => ({
  id: (1_750_000_000_000_000_000n + BigInt(n)).toString(),
  username: `member${n}`,
  global_name: `Member ${n}`,
  avatar: `m${n}`,
  ...memberLook(n),
}));

for (const [n, person] of listed.entries()) {
  userById.set(person.id, person);
  presences[person.id] = lookPresence(n);
  if (!args["member-looks"]) continue;
  if (n % 8 === 0) memberRoles.set(person.id, [MODS]);
  lookProfiles.set(person.id, {
    bio: `Member ${n} of a busy server. Likes **bold** things and \`code\`.`,
    pronouns: ["they/them", "she/her", "he/him"][n % 3]!,
    banner: n % 10 === 0 ? "a_memberbanner" : n % 2 === 0 ? `mbanner${n}` : null,
    accent_color: n % 2 === 1 ? 0x5865f2 + n * 997 : null,
  });
}

if (args["member-looks"]) serverRoles.find((role) => role.id === MODS)!.icon = "modsicon";
