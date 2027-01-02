// Command-line options, the environment, tokens, the fixture's ids and the shared fixtures folder.
import { parseArgs } from "node:util";
import { readEnv } from "../../fake_discord_env.ts";
import type { User } from "./users.ts";
import type { World } from "../app/env.ts";

export const { values: args } = parseArgs({
  options: {
    port: { type: "string", default: "18400" },
    host: { type: "string", default: "127.0.0.1" },
    // The address the voice server is told to be at, for a client that
    // reaches this machine by another than `host`, as an Android emulator does.
    "voice-address": { type: "string" },
    extra: { type: "string", default: "56" },
    servers: { type: "string", default: "1" },
    dms: { type: "string", default: "0" },
    images: { type: "string", default: "0" },
    channels: { type: "string", default: "0" },
    authors: { type: "string", default: "0" },
    members: { type: "string", default: "0" },
    "name-styles": { type: "boolean", default: false },
    "member-looks": { type: "boolean", default: false },
    "full-profiles": { type: "boolean", default: false },
    nitro: { type: "boolean", default: false },
    folders: { type: "boolean", default: false },
    "folder-size": { type: "string", default: "3" },
    "cdn-delay": { type: "string", default: "0" },
    unread: { type: "string", default: "5" },
    env: { type: "string" },
  },
});

/** The env of `--env`, read; its content replaces the fixture's once the
 *  fixture is made, as `world`. */
export const env = args.env ? await readEnv(args.env) : undefined;

export let world: World | undefined;
export function setWorld<T extends typeof world>(value: T): T {
  world = value;
  return value;
}

export const TOKEN = "icebreak-test-token";

// Bea, a second account for the account switcher: her login is
// `icebreak-test-token-two`, and the API and gateway answer her as the signed
// in user when she presents it. She sees the same server as Alice; only who
// she is differs. Icebreak links her with ICEBREAK_DISCORD_TEST_SECOND_ACCOUNT=1.
export const SECOND_TOKEN = "icebreak-test-token-two";

export const BEA: User = { id: "1400000000000000099", username: "bea", global_name: "Bea", avatar: "bea1" };

// The login the API and gateway take, which POST /_control/refresh-token
// changes through the next READY.
export let apiToken = TOKEN;
export function setApiToken<T extends typeof apiToken>(value: T): T {
  apiToken = value;
  return value;
}

export let refreshingTo: string | null = null;
export function setRefreshingTo<T extends typeof refreshingTo>(value: T): T {
  refreshingTo = value;
  return value;
}

/** Whether Alice has Nitro: `--nitro`, or POST /_control/nitro, with ?off
 *  to take it away again, which tells her session with USER_UPDATE. */
export let nitro = args.nitro;
export function setNitro<T extends typeof nitro>(value: T): T {
  nitro = value;
  return value;
}

export const DISCORD_EPOCH = 1_420_070_400_000n;

export const HEARTBEAT_INTERVAL = 41_250;

export const CHAT_INTERVAL = 2_000;

// Fixed ids, so runs compare.
export const GUILD = "1400000000000000100";

/** A server Alice isn't in, which shows its profile only to its members. */
export const PRIVATE_GUILD = "1400000000000000990";

export const CATEGORY = "1400000000000000101";

export const GENERAL = "1400000000000000102";

export const LOUNGE = "1400000000000000103";

// A bot makes a room for whoever joins Create Room and moves them there.
export const CREATE_ROOM = "1400000000000000104";

export const ALICES_ROOM = "1400000000000000105";

// The Leads' voice channel, hidden from Alice; see /_control/hidden-voice.
export const LEADS_ROOM = "1400000000000000107";

// #ideas, a forum: its posts are threads.
export const FORUM = "1400000000000000106";

export const MODS = "1400000000000000110";

// Only those who may mention everyone can mention Bots.
export const BOTS = "1400000000000000111";

// Alice's own role.
export const CREW = "1400000000000000112";

// Carol's Leads rank above Alice's Staff, which moderates those below it.
export const LEADS = "1400000000000000113";

export const STAFF = "1400000000000000114";

export const DM_BOB = "1400000000000000120";

export const WEEKEND = "1400000000000000121";

export const DM_DAVE = "1400000000000000122";

export const REQUEST_ERIN = "1400000000000000123";

export const SPAM_FRANK = "1400000000000000124";

export const EMOJI_TALK = "1400000000000000300";

export const EMOJI_PARTY = "1400000000000000301";

export const STICKER_WAVE = "1400000000000000310";

export const STICKER_BOUNCE = "1400000000000000311";

export const STICKER_LOTTIE = "1400000000000000312";

// Discord's default packs' stickers, which the picker offers beside the
// server's own.
export const STICKER_WUMPUS = "1400000000000000330";

export const STICKER_PARTY = "1400000000000000331";

export const STICKER_PUFF = "1400000000000000332";

export const ALICE = "1400000000000000001";

/** The profile effect Bob equips: an intro layer and a looping one over the card. */
export const PROFILE_EFFECT = "1500000000000000010";

/** The profile frame Dave equips, a staple over the top and a border down
 *  the sides, which GET /collectibles-products/{sku} describes; its layers
 *  are served at /media/v1/collectibles-shop/{sku}/{layer}/static. Dave's
 *  banner moves: its hash starts with `a_`, and its GIF is
 *  testing/fixtures/gifs/hello.gif. */
export const PROFILE_FRAME = "1500000000000000011";

// The SKUs that are nameplates, whose pictures are strips.
export const nameplateSkus = new Set<string>();

// How many times a collectible's animated picture was asked for.
export let collectibleAnimations = 0;
export function setCollectibleAnimations<T extends typeof collectibleAnimations>(value: T): T {
  collectibleAnimations = value;
  return value;
}

export const fixtures = new URL("../../fixtures/", import.meta.url);
