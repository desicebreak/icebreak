// Calls in DMs and groups: ringing, joining and leaving.
import { DM_BOB } from "../base/config.ts";
import { relationships, userById, users } from "../base/users.ts";
import { byId, post, type Private } from "../chat/messages.ts";
import { voice, wireVoiceState, type VoiceState } from "./voice_state.ts";
import { dispatch } from "../gateway/gateway.ts";
import { moved } from "./rooms.ts";
import { dispatched } from "../chat/wire_message.ts";

// --- DM calls -----------------------------------------------------------------
// Calls in DMs and group DMs, by channel id: whom each rings, and its message.
// Bob answers when Alice rings him in their DM; in a group nobody does, and
// the ringing stops after RING_MS. POST /_control/call makes Bob call Alice
// (with ?group, in Weekend plans), and POST /_control/hang-up makes everyone
// but Alice leave DM calls, back to the Lounge if they were there. Joining one connects with the call's channel as
// the voice server's server id. Alice may ring only her friends in a DM, as
// GET /channels/{id}/call says; Dave isn't one until he accepts her request.

type Call = { ringing: Set<string>; message: string; rang: number; region: string };

export const calls = new Map<string, Call>();

const ANSWER_MS = 3000;

const RING_MS = 30_000;

export const callToken = (channel: string) => `call-token-${channel}`;

/** Where people in the Lounge were before a DM call, to return after it. */
export const returnTo = new Map<string, VoiceState>();

/** Puts `user` in a DM call, leaving wherever they were. */
export function joinCall(user: string, channel: string, origin: string) {
  const before = voice.get(user);
  if (before?.guild) returnTo.set(user, before);
  voice.set(user, { guild: null, channel, self_mute: false, self_deaf: false, session: `voice-${user}` });
  moved(user, before, origin);
}

export const ringable = (dm: Private) => dm.type === 3 || dm.recipients.every((user) => relationships.get(user.id) === 1);

export function wireCall(channel: string) {
  const call = calls.get(channel)!;
  return {
    channel_id: channel,
    message_id: call.message,
    region: call.region,
    ringing: [...call.ringing],
    voice_states: [...voice]
      .filter(([, state]) => state.guild === null && state.channel === channel)
      .map(([user, state]) => wireVoiceState(user, state)),
    embedded_activities: [],
  };
}

/** `user` joined a DM call: starting it, with its message, or answering it. */
export function joinedCall(channel: string, user: string, origin: string) {
  const call = calls.get(channel);
  if (call) {
    call.ringing.delete(user);
    const message = byId.get(call.message);
    message?.call?.participants.add(user);
    dispatch("CALL_UPDATE", wireCall(channel));
    return;
  }
  const message = post(channel, userById.get(user)!, "", Date.now(), { type: 3, call: { participants: new Set([user]) } });
  calls.set(channel, { ringing: new Set(), message: message.id, rang: 0, region: "rotterdam" });
  dispatch("MESSAGE_CREATE", dispatched(message, origin));
  dispatch("CALL_CREATE", wireCall(channel));
}

/** Someone left a DM call; the last to leave ends it. */
export function leftCall(channel: string, origin: string) {
  const call = calls.get(channel);
  if (!call) return;
  const inCall = [...voice.values()].some((state) => state.guild === null && state.channel === channel);
  if (inCall) {
    dispatch("CALL_UPDATE", wireCall(channel));
    return;
  }
  calls.delete(channel);
  dispatch("CALL_DELETE", { channel_id: channel });
  const message = byId.get(call.message);
  if (message?.call) {
    message.call.ended = Date.now();
    dispatch("MESSAGE_UPDATE", dispatched(message, origin));
  }
}

/** Rings these people for a DM call; Bob answers in his DM with Alice. */
export function ring(channel: string, people: string[], origin: string) {
  const call = calls.get(channel)!;
  for (const user of people) call.ringing.add(user);
  const rang = ++call.rang;
  dispatch("CALL_UPDATE", wireCall(channel));
  // Only the latest ringing of this call stops.
  setTimeout(() => {
    if (calls.get(channel) !== call || call.rang !== rang || !call.ringing.size) return;
    call.ringing.clear();
    dispatch("CALL_UPDATE", wireCall(channel));
  }, RING_MS);
  if (channel === DM_BOB && people.includes(users.bob.id)) {
    setTimeout(() => {
      if (calls.get(channel)?.ringing.has(users.bob.id)) joinCall(users.bob.id, channel, origin);
    }, ANSWER_MS);
  }
}
