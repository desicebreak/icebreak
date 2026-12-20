// The soundboard's sounds and playing them.
import { readFileSync } from "node:fs";
import { EMOJI_TALK, fixtures, GUILD } from "../base/config.ts";
import { users } from "../base/users.ts";
import { voice } from "./voice_state.ts";
import { dispatch } from "../gateway/gateway.ts";

// --- Soundboard ---------------------------------------------------------------

export type SoundboardSound = {
  sound_id: string; name: string; volume: number; emoji_id: string | null; emoji_name: string | null;
  guild_id?: string; user_id: string; available: boolean;
};

/** Discord's own sounds, as GET /soundboard-default-sounds gives them. */
export const DEFAULT_SOUNDS: SoundboardSound[] = [
  ["1", "quack", "🦆"], ["2", "airhorn", "🔊"], ["3", "cricket", "🦗"],
  ["4", "golf clap", "⛳"], ["5", "sad horn", "🎺"], ["7", "ba dum tss", "🥁"],
].map(([sound_id, name, emoji_name]) => ({
  sound_id: sound_id!, name: name!, volume: 1, emoji_id: null, emoji_name: emoji_name!, user_id: "0", available: true,
}));

const SOUND_LAUGH = "1400000000000000320";

export const SOUND_APPLAUSE = "1400000000000000321";

/** "Server"'s sounds: Bob's laugh, with :talk:, and Carol's applause. */
export const serverSounds: SoundboardSound[] = [
  { sound_id: SOUND_LAUGH, name: "Bob's laugh", volume: 0.8, emoji_id: EMOJI_TALK, emoji_name: "talk", guild_id: GUILD, user_id: users.bob.id, available: true },
  { sound_id: SOUND_APPLAUSE, name: "Applause", volume: 1, emoji_id: null, emoji_name: "👏", guild_id: GUILD, user_id: users.carol.id, available: true },
];

/** What the CDN serves for a sound: Discord's as MP3, the server's as Ogg. */
export const soundFiles = {
  mp3: readFileSync(new URL("soundboard-tone.mp3", fixtures)),
  ogg: readFileSync(new URL("voice-tone.ogg", fixtures)),
};

/** Sounds Alice played, as she sent them. */
export const soundboardSends: unknown[] = [];

/** Join sounds Alice asked for: the channel and what she sent. */
export const customCallSounds: unknown[] = [];

/** `user` plays `sound` in the voice channel or DM call they're in, which
 *  everyone there hears of, as Discord does. */
export function playSound(user: string, sound: SoundboardSound) {
  const state = voice.get(user);
  if (!state) return false;
  dispatch("VOICE_CHANNEL_EFFECT_SEND", {
    channel_id: state.channel, guild_id: state.guild ?? undefined, user_id: user,
    sound_id: sound.sound_id, sound_volume: sound.volume,
    emoji: sound.emoji_name ? { id: sound.emoji_id, name: sound.emoji_name } : null,
    animation_type: null, animation_id: 0,
  });
  return true;
}
