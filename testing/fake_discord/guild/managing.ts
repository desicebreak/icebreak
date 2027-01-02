// "Server"'s AutoMod rules, rules form, template and what Server Discovery
// asks of it, as its settings' AutoMod, Access and Server Template keep them.
import { BOTS, GENERAL, GUILD, MODS } from "../base/config.ts";
import { users } from "../base/users.ts";

export type AutoModRule = {
  id: string; guild_id: string; name: string; creator_id: string; event_type: number; trigger_type: number;
  trigger_metadata: Record<string, unknown>;
  actions: { type: number; metadata?: Record<string, unknown> }[];
  enabled: boolean; exempt_roles: string[]; exempt_channels: string[];
};

const RULES = (): AutoModRule[] => [
  {
    id: "1400000000000000401", guild_id: GUILD, name: "Block Mention Spam", creator_id: users.bob.id, event_type: 1, trigger_type: 5,
    trigger_metadata: { mention_total_limit: 20, mention_raid_protection_enabled: false },
    actions: [{ type: 1, metadata: {} }], enabled: true, exempt_roles: [MODS], exempt_channels: [],
  },
  {
    id: "1400000000000000402", guild_id: GUILD, name: "No spoilers", creator_id: users.bob.id, event_type: 1, trigger_type: 1,
    trigger_metadata: { keyword_filter: ["finale*", "the ending"], regex_patterns: ["s\\d{2}e\\d{2}"], allow_list: ["finale party"] },
    actions: [
      { type: 1, metadata: { custom_message: "Keep spoilers out of here, please." } },
      { type: 2, metadata: { channel_id: GENERAL } },
      { type: 3, metadata: { duration_seconds: 300 } },
    ],
    enabled: false, exempt_roles: [MODS, BOTS], exempt_channels: [],
  },
];

const FORM = () => ({
  version: "2026-01-01T00:00:00.000000+00:00" as string | null,
  description: "Read the rules before chatting." as string | null,
  form_fields: [
    {
      field_type: "TERMS",
      label: "Read and agree to the server rules",
      required: true,
      values: ["Be respectful.", "Keep channels on topic."],
    },
  ] as Record<string, unknown>[],
});

export type Template = { code: string; name: string; description: string | null; usage_count: number; created_at: string; updated_at: string; is_dirty: boolean | null };

export const managing = { rules: RULES(), form: FORM(), template: null as Template | null };

export function resetManaging() {
  Object.assign(managing, { rules: RULES(), form: FORM(), template: null });
}
