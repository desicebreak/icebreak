// Logging in by QR code, and the captcha on invites.
import { json } from "../base/http.ts";
import type { Socket } from "./gateway.ts";

// --- Remote login ---------------------------------------------------------
// Linking by QR code: the client sends its RSA public key, proves it can read
// a nonce encrypted to it, and gets a code to show. Scanning sends who
// scanned, and confirming a ticket that the API trades for the login, both
// encrypted to the key.

export const REMOTE_AUTH_TIMEOUT_MS = 120_000;

export const remoteLogins = new Set<Socket>();

// How many times Alice signed out with POST /auth/logout.
export let logouts = 0;
export function setLogouts<T extends typeof logouts>(value: T): T {
  logouts = value;
  return value;
}

/** Whether joining by an invite asks for a captcha first, and answers that
 *  the server has a verification form. */
export let inviteCaptcha = false;
export function setInviteCaptcha<T extends typeof inviteCaptcha>(value: T): T {
  inviteCaptcha = value;
  return value;
}

export let inviteForm = false;
export function setInviteForm<T extends typeof inviteForm>(value: T): T {
  inviteForm = value;
  return value;
}

export const TICKET_CAPTCHA = {
  captcha_key: ["captcha-required"],
  captcha_service: "hcaptcha",
  captcha_sitekey: "fake-sitekey",
  captcha_rqdata: "fake-rqdata",
  captcha_rqtoken: "fake-rqtoken",
  captcha_session_id: "fake-session",
};

export const SECOND_TICKET_CAPTCHA = {
  ...TICKET_CAPTCHA,
  captcha_rqdata: "second-rqdata",
  captcha_rqtoken: "second-rqtoken",
  captcha_session_id: "second-session",
};

type TicketExchange = {
  captchas: { challenge: typeof TICKET_CAPTCHA; solution: string }[];
  reject: boolean;
};

export let nextTicket: TicketExchange = { captchas: [], reject: false };
export function setNextTicket<T extends typeof nextTicket>(value: T): T {
  nextTicket = value;
  return value;
}

export const tickets = new Map<string, TicketExchange & { key: CryptoKey }>();

export function invalidRemoteTicket() {
  return json({ message: "Invalid remote authentication ticket", code: 20042 }, 404);
}

export async function seal(key: CryptoKey, data: Uint8Array | string): Promise<string> {
  const bytes = typeof data === "string" ? new TextEncoder().encode(data) : data;
  return Buffer.from(await crypto.subtle.encrypt({ name: "RSA-OAEP" }, key, bytes)).toString("base64");
}

export async function remoteAuthMessage(ws: Socket, text: string) {
  const login = ws.data.remoteAuth!;
  const message = JSON.parse(text);
  switch (message.op) {
    case "heartbeat":
      ws.send(JSON.stringify({ op: "heartbeat_ack" }));
      break;
    case "init":
      login.key = await crypto.subtle.importKey(
        "spki",
        Buffer.from(String(message.encoded_public_key), "base64"),
        { name: "RSA-OAEP", hash: "SHA-256" },
        false,
        ["encrypt"],
      );
      login.nonce = crypto.getRandomValues(new Uint8Array(32));
      ws.send(JSON.stringify({ op: "nonce_proof", encrypted_nonce: await seal(login.key, login.nonce) }));
      break;
    case "nonce_proof": {
      const expected = Buffer.from(await crypto.subtle.digest("SHA-256", login.nonce!)).toString("base64url");
      if (message.proof !== expected) {
        ws.close(4003, "Invalid nonce proof");
        return;
      }
      login.fingerprint = Buffer.from(crypto.getRandomValues(new Uint8Array(24))).toString("base64url");
      ws.send(JSON.stringify({ op: "pending_remote_init", fingerprint: login.fingerprint }));
      break;
    }
  }
}

/** Does `step` to every remote login showing a code, and says how many there were. */
export async function eachRemoteLogin(step: (ws: Socket, key: CryptoKey) => Promise<void> | void): Promise<Response> {
  const showing = [...remoteLogins].filter((ws) => ws.data.remoteAuth?.fingerprint && ws.data.remoteAuth.key);
  for (const ws of showing) await step(ws, ws.data.remoteAuth!.key!);
  return new Response(`${showing.length} codes\n`);
}
