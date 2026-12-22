// Saved messages, For Later's bookmarks and reminders: the list, saving one
// with or without a `due_at`, and forgetting it, as docs.discord.food's "Saved
// Message Structure" has them.
import { empty, json, notFound } from "../base/http.ts";
import { byId, guildOf } from "../chat/messages.ts";
import { wireMessage } from "../chat/wire_message.ts";
import { dispatch } from "../gateway/gateway.ts";

type SaveData = {
  channel_id: string;
  message_id: string;
  guild_id?: string;
  saved_at: string;
  due_at: string | null;
};

// By message id, in the order saved.
export const savedMessages = new Map<string, SaveData>();
// Whether the account ever saved one: Discord refuses to list them before that.
let everSaved = false;
// What the client sent: each save, with its due_at, and each removal.
export const savedRequests: { method: string; channel_id: string; message_id: string; due_at?: string | null }[] = [];

function wireSaved(data: SaveData, origin: string) {
  const message = byId.get(data.message_id);
  return { message: message ? wireMessage(message, origin) : null, save_data: data };
}

export async function savedMessageRoutes(req: Request, path: string, origin: string, url: URL, method: string): Promise<Response | null> {
  if (method === "GET" && path === "/users/@me/saved-messages") {
    if (!everSaved) return notFound("Unknown Saved Messages", 10133);
    return json({ results: [...savedMessages.values()].map((data) => wireSaved(data, origin)) });
  }
  const m = path.match(/^\/users\/@me\/saved-messages\/(\d+)\/(\d+)$/);
  if (!m) return null;
  const [channel_id, message_id] = [m[1]!, m[2]!];
  if (method === "PUT") {
    const body: any = await req.json().catch(() => ({}));
    const due_at = body.due_at ?? null;
    if (due_at !== null && Number.isNaN(Date.parse(due_at))) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    savedRequests.push({ method, channel_id, message_id, due_at });
    const held = savedMessages.get(message_id);
    if (!held && byId.get(message_id)?.channel !== channel_id) return notFound("Unknown Message", 10008);
    // At most 200 without a reminder.
    const bookmarks = [...savedMessages.values()].filter((data) => data.due_at === null && data.message_id !== message_id);
    if (due_at === null && bookmarks.length >= 200) return json({ message: "Maximum number of saved messages reached (200)", code: 30001 }, 400);
    const data: SaveData = {
      channel_id,
      message_id,
      ...guildOf(channel_id),
      saved_at: held?.saved_at ?? new Date().toISOString(),
      due_at,
    };
    everSaved = true;
    savedMessages.set(message_id, data);
    const saved = wireSaved(data, origin);
    dispatch("SAVED_MESSAGE_CREATE", saved);
    return json(saved);
  }
  if (method === "DELETE") {
    savedRequests.push({ method, channel_id, message_id });
    if (!savedMessages.delete(message_id)) return notFound("Unknown Message", 10008);
    dispatch("SAVED_MESSAGE_DELETE", { channel_id, message_id });
    return empty();
  }
  return null;
}
