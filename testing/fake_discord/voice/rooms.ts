// The rooms made on request, and moving people between calls.
import { ALICE, ALICES_ROOM, CATEGORY, GUILD, LEADS, LEADS_ROOM } from "../base/config.ts";
import { userById } from "../base/users.ts";
import { bit } from "../base/ids.ts";
import { voice, wireVoiceState, type VoiceState } from "./voice_state.ts";
import { dispatch, send, type Socket } from "../gateway/gateway.ts";
import { guildChannel } from "../guild/channels.ts";
import { MOVED_VOICE_TOKEN, setVoiceToken, voiceEndpoint, voiceToken } from "./voice_types.ts";
import { joinedCall, leftCall } from "./calls.ts";
import { memberIn } from "../app/env.ts";
import { guild } from "../guild/guild_wire.ts";

/** Whether the bot made Alice's room. */
export let roomMade = false;

// POST /_control/hidden-voice makes the Leads' voice channel, which only
// Leads see, and moves Carol and Dave into it from the Lounge. Alice isn't a
// Lead, so Discord sends it to her as it sends a channel she may not view:
// with the OBFUSCATED flag (1 << 17), its name and topic as "___hidden___",
// and who is in it all the same, in READY's voice states and
// VOICE_STATE_UPDATE. POST /_control/voice-reset moves them back.
export let leadsRoomMade = false;
export function setLeadsRoomMade<T extends typeof leadsRoomMade>(value: T): T {
  leadsRoomMade = value;
  return value;
}

/** The Leads' voice channel, as Discord sends it to Alice. */
export function leadsRoom() {
  return {
    ...guildChannel(LEADS_ROOM, "___hidden___", 2, 4, CATEGORY),
    flags: bit(17),
    topic: "___hidden___",
    permission_overwrites: [
      { id: GUILD, type: 0, allow: "0", deny: String(bit(10)) },
      { id: LEADS, type: 0, allow: String(bit(10)), deny: "0" },
    ],
  };
}

/** The bot moves Alice from Create Room to her own room, making it the first
 *  time, which puts her call on another voice server. */
export function makeRoom(ws: Socket) {
  if (!roomMade) {
    roomMade = true;
    dispatch("CHANNEL_CREATE", guild().channels.find((made) => made.id === ALICES_ROOM));
  }
  voice.get(ALICE)!.channel = ALICES_ROOM;
  announce(ALICE);
  setVoiceToken(MOVED_VOICE_TOKEN);
  send(ws, 0, { guild_id: GUILD, token: MOVED_VOICE_TOKEN, endpoint: voiceEndpoint(ws) }, "VOICE_SERVER_UPDATE");
}

/** Tells everyone where `user` is in voice now. */
export function announce(user: string) {
  const state = voice.get(user)!;
  const wire = wireVoiceState(user, state);
  dispatch("VOICE_STATE_UPDATE", state.guild ? { ...wire, member: memberIn(state.guild, userById.get(user)!) } : wire);
}

/** Tells everyone `user` moved in voice from `before`: leaving a server's
 * channel or a DM call, joining one, or changing their state in it. */
export function moved(user: string, before: VoiceState | undefined, origin: string) {
  const now = voice.get(user);
  if (before && (before.guild !== now?.guild || before.channel !== now?.channel)) {
    const wire = wireVoiceState(user, undefined, before.guild);
    dispatch("VOICE_STATE_UPDATE", before.guild ? { ...wire, member: memberIn(before.guild, userById.get(user)!) } : wire);
    if (!before.guild) leftCall(before.channel, origin);
  }
  if (!now) return;
  announce(user);
  if (!now.guild && before?.channel !== now.channel) joinedCall(now.channel, user, origin);
}
