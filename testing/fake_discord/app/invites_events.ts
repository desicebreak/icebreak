// Gift codes, invites, OAuth, scheduled events and uploads.
import { ALICE, GUILD, LOUNGE } from "../base/config.ts";
import { users } from "../base/users.ts";
import { iso } from "../base/ids.ts";
import { wireUser } from "../base/looks.ts";
import { DAY } from "../guild/guild.ts";

/** Each gift redemption, oldest first, for GET /_control/gift-redeems. */
export const giftRedeems: Record<string, unknown>[] = [];

/** The code of Bob's gift of Nitro to Alice. */
export const GIFT_CODE = "2CG6SV9QtRxerJTgCYNDnU7M";

/** A gift of Nitro that needs a payment source to redeem. */
export const PAID_GIFT_CODE = "AbCdEfGhIjKlMnOp";

/** The invites Alice made, oldest first, for GET /_control/invites. */
export const invites: Record<string, unknown>[] = [];

/** Each join by an invite, oldest first, for GET /_control/invite-joins. */
export const inviteJoins: Record<string, unknown>[] = [];

/** Each authorization of an application, oldest first, for
 *  GET /_control/oauth-authorizations. */
export const oauthAuthorizations: Record<string, unknown>[] = [];

/** The application authorizing from a link adds, Alien App. */
export const OAUTH_APP = "157730590492196864";

/** Each change of Alice's interest in the scheduled event, oldest first,
 *  for GET /_control/event-interest. */
export const eventInterest: Record<string, unknown>[] = [];

/** The scheduled event in "Server"'s Lounge, and whether Alice is
 *  interested in it. */
export const SCHEDULED_EVENT = "1400000000000000901";

export let eventInterested = false;
export function setEventInterested<T extends typeof eventInterested>(value: T): T {
  eventInterested = value;
  return value;
}

/** The scheduled event, as READY and GET /guilds/{id}/scheduled-events/{id}
 *  give it, without the count of the interested only the GET adds. */
export function scheduledEvent() {
  return {
    id: SCHEDULED_EVENT,
    guild_id: GUILD,
    channel_id: LOUNGE,
    creator_id: users.bob.id ?? null,
    creator: wireUser(users.bob),
    name: "Alien meetup",
    description: "Aliens only!",
    scheduled_start_time: iso(Date.now() + DAY),
    scheduled_end_time: iso(Date.now() + DAY + 3_600_000),
    privacy_level: 2,
    status: 1,
    entity_type: 2,
    entity_id: null,
    entity_metadata: null,
    image: null,
    recurrence_rule: null,
    guild_scheduled_event_exceptions: [],
  };
}

/** The scheduled events made with POST /guilds/{id}/scheduled-events. */
export const madeEvents: Record<string, unknown>[] = [];

/** Alice's subscription to the event, for the whole series. */
export function eventSubscription(response = 1) {
  return { guild_scheduled_event_id: SCHEDULED_EVENT, guild_scheduled_event_exception_id: null, user_id: ALICE, response };
}

/** Files uploaded for a message that isn't sent yet, by uploaded filename. */
export const uploads = new Map<string, { filename: string; data?: Uint8Array }>();

export let uploadCount = 0;
export function setUploadCount<T extends typeof uploadCount>(value: T): T {
  uploadCount = value;
  return value;
}
