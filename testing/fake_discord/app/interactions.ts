// Answers to buttons, menus and forms.
import { byId, nextId, type Message } from "../chat/messages.ts";
import { dispatch } from "../gateway/gateway.ts";
import { answerAutocomplete, answerCommand } from "./commands.ts";
import { statusBot } from "./external.ts";
import { dispatched, wireMessage } from "../chat/wire_message.ts";

// --- Interactions ---
/** Each body Alice sent to POST /interactions, oldest first, for
 *  GET /_control/interactions. */
export const interactionsSent: Record<string, unknown>[] = [];

/** The ids of the forms Status Bot opened, which a submit names. */
export const formsOpened = new Set<string>();

export const EPHEMERAL = 1 << 6;

/** An answer still being made: the app's "is thinking…". */
export const LOADING = 1 << 7;

/** Status Bot's answer to Alice's interaction `id`, through the gateway, as
 *  Discord passes on an app's: see the header. `files` are the files sent
 *  with a command, by their index. */
export function answerInteraction(body: any, id: string, origin: string, files: Map<string, Blob>) {
  const nonce = body.nonce;
  if (body.type === 4) {
    answerAutocomplete(body);
    return;
  }
  dispatch("INTERACTION_CREATE", { id, nonce });
  if (body.type === 2) {
    answerCommand(body, id, origin, files);
    return;
  }
  if (body.type === 5) {
    dispatch("INTERACTION_SUCCESS", { id, nonce });
    // A file upload's values name the attachments sent with it, by index.
    const named = new Map<string, string>((body.data?.attachments ?? []).map((file: any) => [file.id, file.filename]));
    const entered = (body.data?.components ?? [])
      .map((row: any) => row.component ?? row.components?.[0])
      .filter((field: any) => field && field.type !== 10)
      .map((field: any) => field.type === 19
        ? (field.values ?? []).map((index: number) => named.get(String(index)) ?? "?").join(", ")
        : String(field.value ?? (field.values ?? []).join(", ")));
    // Only Alice sees it: sent to her session alone, without the server, and
    // never in the channel's history.
    const reply: Message = {
      id: nextId(Date.now()), channel: body.channel_id, author: statusBot,
      content: `Noted: ${entered.join("; ")}`, type: 0, files: [], reactions: [], flags: EPHEMERAL,
    };
    dispatch("MESSAGE_CREATE", wireMessage(reply, origin));
    return;
  }
  switch (body.data?.custom_id) {
    case "fail":
      dispatch("INTERACTION_FAILURE", { id, nonce, reason_code: 1 });
      return;
    case "slow":
      return;
    case "survey": {
      const form = nextId(Date.now());
      formsOpened.add(form);
      dispatch("INTERACTION_MODAL_CREATE", {
        id: form, nonce, channel_id: body.channel_id, custom_id: "deploy-survey", title: "How did the deploy go?",
        application: { id: statusBot.id, name: "Status Bot", icon: null },
        components: [
          { type: 10, id: 1, content: "## Deploy **v2.4**\nTell us how it went. Answers go to the *release team* only." },
          {
            type: 18, id: 2, label: "Rating", description: "How smooth was it?",
            component: { type: 21, id: 3, custom_id: "rating", options: [
              { label: "Smooth", value: "smooth", description: "Nothing to report" },
              { label: "Bumpy", value: "bumpy", default: true },
              { label: "Broken", value: "broken" },
            ] },
          },
          {
            type: 18, id: 4, label: "What broke", description: "Pick any that apply",
            component: { type: 22, id: 5, custom_id: "areas", required: false, min_values: 0, max_values: 2, options: [
              { label: "Chat", value: "chat" }, { label: "Calls", value: "calls" }, { label: "Bots", value: "bots" },
            ] },
          },
          { type: 18, id: 6, label: "Screenshots", description: "Up to two", component: { type: 19, id: 7, custom_id: "shots", max_values: 2 } },
          { type: 18, id: 8, label: "Follow up with me", component: { type: 23, id: 9, custom_id: "follow", default: true } },
        ],
      });
      return;
    }
    case "form": {
      const form = nextId(Date.now());
      formsOpened.add(form);
      dispatch("INTERACTION_MODAL_CREATE", {
        id: form, nonce, channel_id: body.channel_id, custom_id: "deploy-notes", title: "Deploy notes",
        application: { id: statusBot.id, name: "Status Bot", icon: null },
        components: [
          { type: 10, id: 1, content: "Tell the team what changed." },
          { type: 18, id: 2, label: "Summary", component: { type: 4, id: 3, custom_id: "summary", style: 1, required: true } },
          {
            type: 18, id: 4, label: "Environment",
            component: { type: 3, id: 5, custom_id: "environment", options: [{ label: "Staging", value: "staging" }, { label: "Production", value: "production", default: true }] },
          },
        ],
      });
      return;
    }
    default: {
      dispatch("INTERACTION_SUCCESS", { id, nonce });
      const message = byId.get(body.message_id);
      if (!message) return;
      const picked = body.data?.values?.length ? ` for ${body.data.values.join(", ")}` : "";
      message.content = `${message.content.split("\n")[0]}\n-# Approved by Alice${picked}`;
      message.edited = Date.now();
      dispatch("MESSAGE_UPDATE", dispatched(message, origin));
    }
  }
}
