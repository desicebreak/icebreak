// When the calls in voice channels started.
import "./read_state.ts";
import { syncVoiceStarted } from "../voice/voice_state.ts";

syncVoiceStarted(Math.floor(Date.now() / 1000) - 47 * 60, false);
