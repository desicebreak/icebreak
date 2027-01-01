// The voice server's tokens and the records it keeps of what it received.
import type { Socket } from "../gateway/gateway.ts";
import type { Decoded } from "./keyframes.ts";

// --- Voice server -------------------------------------------------------------
// Discord's voice gateway, version 8, and UDP address discovery. The session
// has no DAVE and its audio is dropped, which is enough for Icebreak to connect.

export const VOICE_TOKEN = "fake-voice-token";

/** The token of the server POST /_control/voice-move moves Alice's call to. */
export const MOVED_VOICE_TOKEN = "fake-voice-token-moved";

/** The token each voice connection identified with, in order, for GET
 *  /_control/voice-identifies. */
export const voiceIdentifies: string[] = [];

/** The packets under 8 bytes, shorter than any RTP or RTCP, that reached the voice server
 *  before each address discovery from that port, as Discord Drover's
 *  priming sends them, for GET /_control/voice-primes: their bytes, in hex,
 *  then "discovery" as the 74-byte ask arrives. */
export const voicePrimes: string[] = [];

/** Voice connections, open until they close. */
export const voiceSockets = new Set<Socket>();

/** The token Alice's voice session holds now: a connection identifying
 *  with the one before is no longer valid, as on Discord. */
export let voiceToken = VOICE_TOKEN;
export function setVoiceToken<T extends typeof voiceToken>(value: T): T {
  voiceToken = value;
  return value;
}

/** Whether POST /_control/voice-discovery?off has the voice server ignore
 *  address discovery. */
export let discoveryOff = false;
export function setDiscoveryOff<T extends typeof discoveryOff>(value: T): T {
  discoveryOff = value;
  return value;
}

export const voiceEndpoint = (ws: Socket) => `${ws.data.origin.replace(/^http/, "ws")}/voice`;

export let ssrcs = 100;
export function setSsrcs<T extends typeof ssrcs>(value: T): T {
  ssrcs = value;
  return value;
}

/** A stream's own socket, as op 14 answers it with its codec. */
type StreamSocket = { send(text: string): void };

/** What a stream connection sent, by its video SSRC. */
export type Received = Decoded & {
  stream: string;
  key: Buffer;
  mode: string;
  /** The video codec Discord chose for the streamer, and its payload type. */
  codec: string;
  payloadType: number;
  /** The video codecs the streamer offered, most wanted first, and whether
   * it can encode each; and its stream socket, for op 14. */
  offers: { name: string; payloadType: number; encode: boolean }[];
  socket?: StreamSocket;
  announced: unknown;
  maxFramerate?: number;
  packets: number;
  undecryptable: number;
  /** Packets dropped as Discord drops them: without the stream id op 12
   * declared, or with a malformed transport sequence number. */
  unattached: number;
  frames: number;
  keyframes: number;
  width: number;
  height: number;
  /** AV1 RTP payloads checked against their aggregation and OBU structure. */
  av1Packets: number;
  av1ValidPackets: number;
  av1MalformedPackets: number;
  av1Frames: number;
  av1Markers: number;
  av1FragmentedPackets: number;
  av1Obus: number;
  /** RTCP sender reports, and the packet count the last one gave. */
  senderReports: number;
  reportedPackets: number;
  /** The stream's sound: Opus packets on its audio SSRC, those that didn't
   * open or weren't Opus, the bytes of Opus in the largest, sender reports,
   * and op 5's speaking value. */
  audioPackets: number;
  audioLargest: number;
  audioUndecryptable: number;
  audioSenderReports: number;
  speaking: number | null;
  /** The streamer's audio SSRC; video and RTX follow it. */
  ssrc: number;
  rtcpCounter: number;
  /** The video packet the fake reported lost, and the resends that came. */
  nacked: number | null;
  retransmitted: number;
  badRetransmissions: number;
  lastRtxPayloadType: number | null;
};

export const received = new Map<number, Received>();

type Av1Validation = { timestamp?: number; fragment?: Buffer };

export const av1Validation = new WeakMap<Received, Av1Validation>();

/** What a call connection sent, by its audio SSRC: Opus packets, those that
 *  didn't open, the silent frames among them and those longer than silence,
 *  and op 5's speaking values. */
export type CallAudio = {
  token: string; packets: number; undecryptable: number; silent: number; voiced: number; speaking: number[]; resumed: number;
  /** For receiver reports: the highest sequence number, extended, at the last one, and the packets reported lost. */
  highest?: number; reported?: number; lost: number; rtcpCounter: number;
};

/** What /_control/voice-link set: a heartbeat ACK's delay, and the audio lost. */
export const voiceLink = { ping: 0, loss: 0 };

export const voiceRecovery = { failures: 0, holdResume: false, rateLimit: false, resumes: 0, limited: 0 };

/** Address discovery asks the voice server passes over, as if lost on the
 *  way: POST /_control/discovery-drop?count=N sets how many more; GET
 *  reports those lost and answered so far. */
export const discovery = { drop: 0, dropped: 0, answered: 0 };

export const callAudio = new Map<number, CallAudio>();

/** Each call connection's SSRC by its voice session, for resuming. */
export const callSessions = new Map<string, number>();

/** Each stream connection's SSRC by its stream token, for resuming; and
 *  POST /_control/stream-drop's resumes and refusals. */
export const streamSessions = new Map<string, number>();

export const streamRecovery = { refuse: false, resumes: 0, identifies: 0 };

/** Each closed call connection's key, by SSRC, for its resume. */
export const resumedKeys = new Map<number, Buffer>();

/** Bob's voice in calls: Opus packets from testing/fixtures/voice-tone.ogg. */
export function oggPackets(file: Buffer): Buffer[] {
  const packets: Buffer[] = [];
  let partial: Buffer[] = [];
  for (let at = 0; at + 27 <= file.length && file.toString("ascii", at, at + 4) === "OggS"; ) {
    const segments = file[at + 26]!;
    let body = at + 27 + segments;
    for (const size of file.subarray(at + 27, at + 27 + segments)) {
      partial.push(file.subarray(body, body + size));
      body += size;
      if (size < 255) {
        packets.push(Buffer.concat(partial));
        partial = [];
      }
    }
    at = body;
  }
  // The first two are the Opus header and tags.
  return packets.slice(2);
}

export const BOB_AUDIO_SSRC = 6000;

/** The same records, by the stream's audio SSRC. */
export const receivedAudio = new Map<number, Received>();

/** And by its RTX SSRC. */
export const receivedRtx = new Map<number, Received>();

/** Previews streamers uploaded: their size, and whether they were JPEGs. */
export const previews: { stream: string; bytes: number; jpeg: boolean }[] = [];

// --- Watching: Bob's recorded stream --------------------------------------------

export type Recorded = { data: Buffer; keyframe: boolean }[];
