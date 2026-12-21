// Who is in which voice channel, and Go Live streams.
import { GUILD, LOUNGE } from "../base/config.ts";
import { users } from "../base/users.ts";
import { dispatch } from "../gateway/gateway.ts";

// --- Voice ------------------------------------------------------------------

// Bob shares his screen with Go Live.
// A voice state's guild is null in a DM or group DM call.
// `mute` and `deaf` are the server's, which a moderator sets.
export type VoiceState = {
  guild: string | null; channel: string; self_mute: boolean; self_deaf: boolean; session: string; self_stream?: boolean; self_video?: boolean;
  mute?: boolean; deaf?: boolean; suppress?: boolean;
};

/** The session of Alice's other client, such as her phone. */
export const OTHER_CLIENT = "voice-alice-phone";

export const startingVoice = (): [string, VoiceState][] => [
  [users.bob.id, { guild: GUILD, channel: LOUNGE, self_mute: false, self_deaf: false, session: "voice-bob", self_stream: true }],
  [users.carol.id, { guild: GUILD, channel: LOUNGE, self_mute: true, self_deaf: false, session: "voice-carol" }],
  [users.dave.id, { guild: GUILD, channel: LOUNGE, self_mute: true, self_deaf: true, session: "voice-dave" }],
];

export const voice = new Map<string, VoiceState>(startingVoice());

/** When each busy server voice channel's session started, in Unix seconds,
 *  with its server; the Lounge's 47 minutes before the fake started. */
export const voiceStarted = new Map<string, { guild: string; at: number }>();

/** The servers op 43 asked about, for /_control/channel-info. */
export const channelInfoRequests: string[] = [];

/** Starts the sessions of server voice channels someone is in now and ends
 *  those of channels nobody is, telling everyone with
 *  VOICE_CHANNEL_START_TIME_UPDATE; `at` is when a new one starts. */
export function syncVoiceStarted(at = Math.floor(Date.now() / 1000), announce = true) {
  const busy = new Map<string, string>();
  for (const state of voice.values()) if (state.guild) busy.set(state.channel, state.guild);
  for (const [channel, started] of voiceStarted) {
    if (busy.has(channel)) continue;
    voiceStarted.delete(channel);
    if (announce) dispatch("VOICE_CHANNEL_START_TIME_UPDATE", { id: channel, guild_id: started.guild, voice_start_time: null });
  }
  for (const [channel, guild] of busy) {
    if (voiceStarted.has(channel)) continue;
    voiceStarted.set(channel, { guild, at });
    if (announce) dispatch("VOICE_CHANNEL_START_TIME_UPDATE", { id: channel, guild_id: guild, voice_start_time: at });
  }
}

// Go Live streams by stream key; Bob's is running from the start. A DM
// call's streams are keyed `call:{channel}:{user}`.
/** `decodes`: the video codecs each viewer's client decodes, for those that
 * don't decode them all. */
type Stream = { viewers: Set<string>; paused: boolean; decodes?: Map<string, string[]> };

export const streamKey = (guild: string | null, channel: string, user: string) =>
  guild ? `guild:${guild}:${channel}:${user}` : `call:${channel}:${user}`;

/** The channel and streamer a stream key names. */
export function streamOf(key: string): { channel?: string; user?: string } {
  const parts = key.split(":");
  return parts[0] === "call" ? { channel: parts[1], user: parts[2] } : { channel: parts[2], user: parts[3] };
}

export const streams = new Map<string, Stream>([[streamKey(GUILD, LOUNGE, users.bob.id), { viewers: new Set(), paused: false }]]);

export function wireStream(key: string, stream: Stream) {
  return { stream_key: key, rtc_server_id: "fake-rtc", region: "fake", viewer_ids: [...stream.viewers], paused: stream.paused };
}

/** A voice state; one that left says where it was in `left`. */
export function wireVoiceState(userId: string, state: VoiceState | undefined, left: string | null = GUILD) {
  return {
    guild_id: state ? state.guild : left,
    channel_id: state?.channel ?? null,
    user_id: userId,
    session_id: state?.session ?? "voice-left",
    self_mute: state?.self_mute ?? false,
    self_deaf: state?.self_deaf ?? false,
    self_video: state?.self_video ?? false,
    self_stream: state?.self_stream ?? false,
    mute: state?.mute ?? false,
    deaf: state?.deaf ?? false,
    suppress: state?.suppress ?? false,
    request_to_speak_timestamp: null,
  };
}
