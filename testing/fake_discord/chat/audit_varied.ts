// A month of a busy server's audit log, for Audit Log's filters, summary
// and details: POST /_control/audit-entries with `{"count": n, "varied": true}`.
import { GENERAL, GUILD, LEADS, LOUNGE, MODS } from "../base/config.ts";
import { users } from "../base/users.ts";
import { bit } from "../base/ids.ts";
import { BANNED, logAudit, type AuditEntry } from "./members.ts";

type Kind = [action: number, target: string, extra: Partial<AuditEntry>];

/** Adds `count` entries of every common kind over the last 30 days, the
 *  same each time. */
export function variedAudit(count: number) {
  const { alice, bob, carol, dave } = users;
  const kinds: Kind[] = [
    [24, dave.id, { changes: [{ key: "nick", old_value: "Dave", new_value: "Dave (away)" }] }],
    [25, carol.id, { changes: [{ key: "$add", new_value: [{ id: LEADS, name: "Leads" }] }] }],
    [72, dave.id, { reason: "Posting the same link again", options: { channel_id: GENERAL, count: "4" } }],
    [20, dave.id, { reason: "Asked to leave, will be back with another account" }],
    [22, BANNED[0]!.id, { reason: "Spamming invites in #general, after two warnings" }],
    [31, MODS, {
      changes: [
        { key: "name", old_value: "Moderators", new_value: "Mods" },
        { key: "permissions", old_value: String(bit(13) + bit(2)), new_value: String(bit(13) + bit(27) + bit(28) + bit(40) + bit(1)) },
        { key: "hoist", old_value: false, new_value: true },
      ],
    }],
    [11, GENERAL, {
      reason: "Quieter evenings",
      changes: [
        { key: "topic", old_value: "Anything goes", new_value: "Talk about anything, but one topic at a time" },
        { key: "rate_limit_per_user", old_value: 0, new_value: 10 },
      ],
    }],
    [40, "2YdTke6Pp", {
      changes: [
        { key: "code", new_value: "2YdTke6Pp" }, { key: "channel_id", new_value: GENERAL },
        { key: "max_uses", new_value: 0 }, { key: "max_age", new_value: 604800 },
      ],
    }],
    [27, "", { options: { count: "1" } }],
    [26, "", { options: { channel_id: LOUNGE, count: "2" } }],
    [74, alice.id, { options: { channel_id: GENERAL, message_id: "1" } }],
    [1, GUILD, {
      changes: [
        { key: "verification_level", old_value: 1, new_value: 2 },
        { key: "default_message_notifications", old_value: 0, new_value: 1 },
      ],
    }],
  ];
  const who = [bob.id, bob.id, alice.id, carol.id, bob.id, alice.id, dave.id];
  const now = Date.now();
  let back = 0;
  for (let n = 0; n < count; n++) {
    const [action, target, extra] = kinds[(n * 7 + (n >> 2)) % kinds.length]!;
    // Uneven days, as people's are.
    back += (1 + ((n * 37) % 11)) * (30 * 86_400_000) / (count * 6.5);
    logAudit(action, target || null, extra, who[(n * 5 + (n >> 1)) % who.length]!, Math.round(now - back));
  }
}
