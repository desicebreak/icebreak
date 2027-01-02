// "Server"'s webhooks, apps and connected services, as Integrations in its
// settings lists them. /_control/guild-reset puts them back.
import { GENERAL, GUILD } from "../base/config.ts";
import { users } from "../base/users.ts";
import { wireUser } from "../base/looks.ts";

/** An id made at `time`, as Discord's snowflakes say when. */
const made = (time: string, n: number) => String((BigInt(Date.parse(time)) - 1420070400000n) * 4194304n + BigInt(n));

/** `statusBot` of app/external.ts, which loads after this file. */
const STATUS_BOT = "1400000000000000007";

/** An incoming webhook of Bob's and a followed channel. */
export const WEBHOOKS = (): any[] => [
  {
    id: made("2026-03-02T10:00:00Z", 1), type: 1, guild_id: GUILD, channel_id: GENERAL,
    name: "Deploys", avatar: null, token: "deploy-token", application_id: null, user: wireUser(users.bob),
  },
  {
    id: made("2026-04-18T10:00:00Z", 2), type: 2, guild_id: GUILD, channel_id: GENERAL,
    name: "Rune #releases", avatar: null, application_id: null, user: wireUser(users.carol),
    source_guild: { id: "1400000000000000777", name: "Rune", icon: null },
    source_channel: { id: "1400000000000000778", name: "releases" },
  },
];

/** A verified bot with commands, an app without a bot, a Twitch channel, and
 *  Status Bot, whose commands the server's index lists. */
export const INTEGRATIONS = (): any[] => [
  {
    id: made("2026-07-07T10:00:00Z", 3), name: "Free Stuff", type: "discord", enabled: true,
    account: { id: "1400000000000000801", name: "Free Stuff" }, user: wireUser(users.bob),
    scopes: ["bot", "applications.commands"],
    application: {
      id: "1400000000000000801", name: "Free Stuff", description: "Tells a channel when a game is free to keep.",
      icon: null, type: null, is_verified: true, is_discoverable: true, is_monetized: false,
      bot: { id: "1400000000000000802", username: "Free Stuff", global_name: null, avatar: null, discriminator: "9821", bot: true },
    },
  },
  {
    id: made("2026-05-20T10:00:00Z", 4), name: "Deploy Notes", type: "discord", enabled: true,
    account: { id: "1400000000000000811", name: "Deploy Notes" }, user: wireUser(users.carol),
    scopes: ["applications.commands"],
    application: {
      id: "1400000000000000811", name: "Deploy Notes", description: "", icon: null, type: null,
      is_verified: false, is_discoverable: false, is_monetized: false,
    },
  },
  {
    id: made("2026-02-11T10:00:00Z", 5), name: "bob_streams", type: "twitch", enabled: true,
    account: { id: "90210", name: "bob_streams" }, user: wireUser(users.bob), syncing: false, role_id: null,
    enable_emoticons: true, expire_behavior: 0, expire_grace_period: 7, synced_at: "2026-07-01T10:00:00Z",
    subscriber_count: 12, revoked: false,
  },
  {
    id: made("2026-01-05T10:00:00Z", 6), name: "Status Bot", type: "discord", enabled: true,
    account: { id: STATUS_BOT, name: "Status Bot" }, user: wireUser(users.bob),
    scopes: ["bot", "applications.commands"],
    application: {
      id: STATUS_BOT, name: "Status Bot", description: "Posts deploys.", icon: null, type: null,
      is_verified: false, is_discoverable: false, is_monetized: false,
      bot: { id: STATUS_BOT, username: "statusbot", global_name: "Status Bot", avatar: null, discriminator: "0", bot: true },
    },
  },
];

/** Who may use each app's commands, by command, or the app's id for all. */
export const commandPermissions = new Map<string, any[]>();

export const webhooks: any[] = WEBHOOKS();
export const integrations: any[] = INTEGRATIONS();
