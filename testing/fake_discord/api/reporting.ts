// Discord's in-app reports of a message and of a server: the menus of
// questions, and the reports filed from them, which /_control/reports lists.
// The message's pages hold every kind of element the app shows for one, and
// one it doesn't know.
import { GUILD } from "../base/config.ts";
import { json } from "../base/http.ts";
import { byId } from "../chat/messages.ts";

export const reports: Record<string, unknown>[] = [];
export let reportRefusals = 0;
/** Makes the next `count` submits fail. */
export function refuseReports(count: number) {
  reportRefusals = count;
}

const element = (type: string, data: unknown = null, name = type, submit = false) =>
  ({ name, type, data, should_submit_data: submit, skip_if_unlocalized: false, is_localized: true });

const node = (id: number, header: string, extra: Record<string, unknown> = {}) => ({
  id,
  key: `NODE_${id}`,
  report_type: null,
  header,
  subheader: null,
  info: null,
  children: [],
  elements: [],
  button: null,
  is_multi_select_required: false,
  is_auto_submit: false,
  ...extra,
});

const next = (target: number) => ({ type: "next", target });

/** A report of a server: its own menu, whose first page shows the server. */
export const GUILD_REPORT_MENU = {
  name: "guild",
  version: "1.0",
  variant: "3",
  language: "en",
  postback_url: "/api/reporting/guild",
  root_node_id: 1,
  success_node_id: 8,
  fail_node_id: 9,
  nodes: Object.fromEntries([
    node(1, "Report Server", {
      subheader: "What's wrong with it?",
      children: [["Spam", 5], ["Abuse or harassment", 5]],
      elements: [element("guild_preview")],
    }),
    node(5, "Report Summary", {
      subheader: "Review your report before submitting.",
      elements: [element("breadcrumbs"), element("guild_preview")],
      button: { type: "submit", target: null },
    }),
    node(8, "Thanks for letting us know", {
      elements: [element("success"), element("leave_guild")],
      button: { type: "done", target: null },
    }),
    node(9, "Something went wrong", { elements: [element("fail")], button: { type: "done", target: null } }),
  ].map((page) => [String(page.id), page])),
};

export const REPORT_MENU = {
  name: "message",
  version: "1.0",
  variant: "6",
  language: "en",
  postback_url: "/api/reporting/message",
  root_node_id: 1,
  success_node_id: 8,
  fail_node_id: 9,
  nodes: Object.fromEntries([
    node(1, "Report Message", {
      subheader: "What's wrong with it?",
      children: [["Spam", 2], ["Abuse or harassment", 3], ["Something else", 4], ["Imminent danger", 7]],
      elements: [element("message_preview"), element("hologram", { sides: 3 })],
    }),
    node(2, "What kind of spam?", {
      elements: [element("checkbox", [["ads", "Unwanted ads"], ["scam", "Scam", "Trying to take money or an account"]], "spam_kind", true)],
      button: next(5),
      is_multi_select_required: true,
    }),
    node(3, "Tell us more", {
      elements: [
        element("dropdown", { title: "Who is it about?", options: [{ value: "me", label: "Me" }, { value: "other", label: "Someone else" }] }, "target", true),
        element("free_text", { title: "Details", subtitle: "Optional", placeholder: "What happened?", rows: 3, character_limit: 40 }, "details", true),
      ],
      button: next(5),
    }),
    node(4, "Something else", {
      info: "This may not break Discord's rules.",
      elements: [
        element("text", { header: "Staying safe", body: "You can block or ignore anyone." }),
        element("external_link", { url: "https://discord.com/guidelines", link_text: "Community Guidelines", link_description: "What isn't allowed" }),
        element("text_line_resource", { title: "Crisis Text Line", body: "Text for free support.", sms: "741741", sms_body: "HOME", is_localized: true }),
      ],
      button: { type: "cancel", target: null },
    }),
    node(5, "Report Summary", {
      subheader: "Review your report before submitting.",
      elements: [element("breadcrumbs"), element("message_preview")],
      button: { type: "submit", target: null },
    }),
    node(7, "Sending your report", { is_auto_submit: true, button: { type: "submit", target: null } }),
    node(8, "Thanks for letting us know", {
      elements: [element("success"), element("block_users"), element("mute_users"), element("delete_message"), element("settings_upsells")],
      button: { type: "done", target: null },
    }),
    node(9, "Something went wrong", { elements: [element("fail")], button: { type: "done", target: null } }),
  ].map((page) => [String(page.id), page])),
};

export async function reportingRoutes(req: Request, path: string, _origin: string, _url: URL, method: string): Promise<Response | null> {
  if (method === "GET" && path === "/reporting/menu/message") {
    return json(REPORT_MENU);
  }
  if (method === "GET" && path === "/reporting/menu/guild") {
    return json(GUILD_REPORT_MENU);
  }
  if (method === "POST" && (path === "/reporting/message" || path === "/reporting/guild")) {
    const menu = path.endsWith("guild") ? GUILD_REPORT_MENU : REPORT_MENU;
    const body: any = await req.json().catch(() => ({}));
    const invalid = () => json({ message: "Invalid Form Body", code: 50035 }, 400);
    if (body.version !== menu.version || body.variant !== menu.variant || body.name !== menu.name || !body.language) return invalid();
    if (!Array.isArray(body.breadcrumbs) || body.breadcrumbs[0] !== menu.root_node_id) return invalid();
    if (!body.breadcrumbs.every((id: unknown) => String(id) in menu.nodes)) return invalid();
    const message = byId.get(String(body.message_id));
    if (menu === GUILD_REPORT_MENU) {
      if (body.guild_id !== GUILD) return json({ message: "Unknown Guild", code: 10004 }, 404);
    } else if (!message || message.channel !== String(body.channel_id)) return json({ message: "Unknown Message", code: 10008 }, 404);
    if (reportRefusals > 0) {
      reportRefusals -= 1;
      return json({ message: "Reports are unavailable right now.", code: 0 }, 400);
    }
    reports.push(body);
    return json({ report_id: String(900000000000000000n + BigInt(reports.length)) });
  }
  return null;
}
