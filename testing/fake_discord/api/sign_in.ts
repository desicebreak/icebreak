// Signing in with a password, without a login: the fingerprint, POST
// /auth/login and what it asks for, and the controls that set it up.
import { TICKET_CAPTCHA } from "../gateway/remote_auth.ts";
import { TOKEN } from "../base/config.ts";
import { empty, json } from "../base/http.ts";

/** The made-up accounts' password. */
export const LOGIN_PASSWORD = "fake-password-for-tests";
export const LOGINS = ["alice@example.com", "+15555550100"];
const FINGERPRINT = "1400000000000000000.fake-fingerprint";
const CODES = { totp: "123456", sms: "654321", backup: "abcd1234", phone: "246810" };

type Way = "totp" | "sms" | "backup";

/** How the next sign-ins go, as POST /_control/password-login set it. */
type Scenario = {
  /** The ways two steps verification offers; none signs in at once. */
  mfa?: Way[];
  webauthn?: boolean;
  /** A new location, allowed by an emailed link or a texted code. */
  location?: "email" | "phone";
  /** An hCaptcha comes first, solved with "solved". */
  captcha?: boolean;
  /** How many tries, or codes, are rate limited first. */
  limit?: number;
  limitCodes?: number;
  account?: "suspended" | "disabled" | "deletion" | "blocked";
};

let scenario: Scenario = {};
let allowed = false;
/** What each request sent, without the password itself. */
let requests: Record<string, unknown>[] = [];
const tickets = new Map<string, { sms: boolean }>();

const refused = (message: string, code: number, status = 400) => json({ message, code }, status);

const formError = (errors: Record<string, [string, string]>) =>
  json({
    message: "Invalid Form Body",
    code: 50035,
    errors: Object.fromEntries(
      Object.entries(errors).map(([field, [code, message]]) => [field, { _errors: [{ code, message }] }]),
    ),
  }, 400);

function limited(): Response | null {
  if (!scenario.limit) return null;
  scenario.limit--;
  return json({ message: "You are being rate limited.", retry_after: 7.2, global: false }, 429);
}

function captcha(req: Request): Response | null {
  if (!scenario.captcha) return null;
  const solved = req.headers.get("x-captcha-key") === "solved"
    && req.headers.get("x-captcha-rqtoken") === TICKET_CAPTCHA.captcha_rqtoken
    && req.headers.get("x-captcha-session-id") === TICKET_CAPTCHA.captcha_session_id;
  if (!solved) return json(TICKET_CAPTCHA, 400);
  scenario.captcha = false;
  return null;
}

function login(body: any): Response {
  const password = typeof body.password === "string" ? body.password : "";
  if (password.length < 8 || password.length > 72) {
    return formError({ password: ["BASE_TYPE_BAD_LENGTH", "Must be between 8 and 72 in length."] });
  }
  if (!LOGINS.includes(body.login) || password !== LOGIN_PASSWORD) {
    const wrong: [string, string] = ["INVALID_LOGIN", "Login or password is invalid."];
    return formError({ login: wrong, password: wrong });
  }
  switch (scenario.account) {
    case "suspended":
      return json({ user_id: "1400000000000000001", suspended_user_token: "fake-suspended-token" }, 403);
    case "disabled":
      return refused("This account is disabled", 20013);
    case "deletion":
      return refused("This account is marked for deletion", 20011);
    case "blocked":
      return refused("Unknown Message", 10008, 403);
  }
  if (scenario.location && !allowed) {
    return scenario.location === "phone"
      ? refused("Phone number verification is required to log in from a new location.", 70007)
      : formError({ login: ["ACCOUNT_LOGIN_VERIFICATION_EMAIL", "New login location detected, please check your e-mail."] });
  }
  const ways = scenario.mfa ?? [];
  if (ways.length === 0 && !scenario.webauthn) {
    return json({ user_id: "1400000000000000001", token: TOKEN, user_settings: { locale: "en-US", theme: "dark" } });
  }
  const ticket = `fake-login-ticket-${crypto.randomUUID()}`;
  tickets.set(ticket, { sms: false });
  return json({
    user_id: "1400000000000000001",
    mfa: true,
    ticket,
    login_instance_id: "fake-login-instance",
    totp: ways.includes("totp"),
    sms: ways.includes("sms"),
    backup: ways.includes("backup"),
    ...(scenario.webauthn ? { webauthn: JSON.stringify({ publicKey: { challenge: "fake", rpId: "discord.com" } }) } : {}),
  });
}

/** A password sign-in's routes, which take no login. A text for a ticket
 *  that isn't a sign-in's goes on to two steps verification's route. */
export async function signInRoutes(req: Request, path: string): Promise<Response | null> {
  if (req.method === "GET" && path === "/experiments") {
    return json({ fingerprint: FINGERPRINT, assignments: [], guild_experiments: [] });
  }
  if (req.method !== "POST" || !/^\/(auth\/(login|authorize-ip|mfa\/(totp|backup|sms(\/send)?))|phone-verifications\/(verify|resend))$/.test(path)) {
    return null;
  }
  const body: any = await req.clone().json().catch(() => ({}));
  if (path === "/auth/mfa/sms/send" && !String(body.ticket).startsWith("fake-login-ticket-")) return null;
  const { password, ...sent } = body;
  requests.push({
    path,
    ...sent,
    ...(password === undefined ? {} : { password_matches: password === LOGIN_PASSWORD }),
    fingerprint: req.headers.get("x-fingerprint"),
    super_properties: req.headers.has("x-super-properties"),
    captcha_key: req.headers.get("x-captcha-key"),
    authorization: req.headers.has("authorization"),
  });
  const held = limited() ?? captcha(req);
  if (held) return held;

  if (path === "/auth/login") return login(body);
  if (path === "/phone-verifications/resend") return empty();
  if (path === "/phone-verifications/verify") {
    return body.code === CODES.phone ? json({ token: "fake-phone-token" }) : refused("Invalid phone verification code", 50035);
  }
  if (path === "/auth/authorize-ip") {
    if (body.token !== "fake-phone-token") return refused("Invalid verification token", 50035);
    allowed = true;
    return empty();
  }
  const ticket = tickets.get(String(body.ticket));
  if (!ticket) return refused("Invalid two-factor auth ticket", 60006);
  if (path === "/auth/mfa/sms/send") {
    ticket.sms = true;
    return json({ phone: "+*******0100" });
  }
  if (scenario.limitCodes) {
    scenario.limitCodes--;
    return json({ message: "You are being rate limited.", retry_after: 2.5, global: false }, 429);
  }
  const way = path.slice("/auth/mfa/".length) as Way;
  // An authenticator's route also takes a backup code, as Discord's does.
  const right = body.code === CODES[way] || (way === "totp" && body.code === CODES.backup);
  if (!(scenario.mfa ?? []).includes(way) || !right || (way === "sms" && !ticket.sms)) {
    return refused("Invalid two-factor code", 60008);
  }
  tickets.delete(String(body.ticket));
  return json({ token: TOKEN, user_settings: { locale: "en-US", theme: "dark" } });
}

/** POST /_control/password-login sets how the next sign-ins go, from a
 *  JSON body; POST /_control/password-login-email is the emailed link being
 *  opened; GET /_control/password-logins lists what was sent. */
export async function signInControls(req: Request, path: string): Promise<Response | null> {
  if (req.method === "POST" && path === "/_control/password-login") {
    scenario = JSON.parse((await req.text()) || "{}");
    allowed = false;
    requests = [];
    tickets.clear();
    return new Response("the next password sign-ins go so\n");
  }
  if (req.method === "POST" && path === "/_control/password-login-email") {
    allowed = true;
    return new Response("the new location is allowed\n");
  }
  if (path === "/_control/password-logins") return json(requests);
  return null;
}
