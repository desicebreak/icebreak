// `--env`: puts the environment's content in place of the fixture's.
import "./member_list.ts";
import { env, setWorld, world } from "../base/config.ts";
import { protoBytes, setSettings, settings } from "../base/settings.ts";
import { syncVoiceStarted, voiceStarted } from "../voice/voice_state.ts";
import { folderEntry } from "../guild/fillers.ts";
import { applyEnv } from "../app/env.ts";

if (env) {
  setWorld(applyEnv(env));
  // The env's people in voice, seated without a word, started their calls
  // as the fixture's did.
  voiceStarted.clear();
  syncVoiceStarted(Math.floor(Date.now() / 1000) - 47 * 60, false);
  // The env's servers, in its order: without a list, clients sort them
  // their own way, as Icebreak does by name.
  const list = world.guilds.map((server) => [...folderEntry([server.id])]).flat();
  setSettings(Buffer.concat([Buffer.from(settings, "base64"), protoBytes(14, new Uint8Array(list))]).toString("base64"));
}
