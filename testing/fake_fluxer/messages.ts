// The messages of the fake's channels, its direct messages and the files the
// media route serves. A test adds to them with:
//   POST /_control/dm       a direct message an account has
//   POST /_control/message  a message someone wrote, with a picture if asked

import { type InstanceState, type Message, json } from "./state";

/** A new snowflake, larger than every one before it. */
export function snowflake(state: InstanceState): string {
  state.snowflake += 1;
  return `${state.snowflake}`;
}

/** The user an account is, as a message's author names it. */
export function author(id: string) {
  return { id, username: `user${id}`, global_name: `User ${id}` };
}

/** A channel's messages, made the first time it is read: one by someone else
 * and one by the account reading, a minute apart. A guild's second channel
 * has seventy, more than one page holds. */
export function channelMessages(state: InstanceState, channel: string, account: string): Message[] {
  let kept = state.messages.get(channel);
  if (!kept) {
    const at = Date.parse("2026-08-31T09:14:02.000Z");
    const written = channel.endsWith("1")
      ? Array.from({ length: 70 }, (_, index) => ["99", `number ${index + 1}`])
      : [
          ["99", `first in ${channel}`],
          [account, `read by ${account}`],
        ];
    kept = written.map(([by, content], index) => ({
      id: `${100 + index}`,
      channel_id: channel,
      author: author(by),
      content,
      timestamp: new Date(at + index * 60_000).toISOString(),
      edited_timestamp: null,
      attachments: [],
      reactions: [],
    }));
    state.messages.set(channel, kept);
  }
  return kept;
}

/** The picture a test's message carries: the app's own icon. */
const PICTURE = `${import.meta.dir}/../../assets/images/icebreak.png`;

export async function messageControl(
  request: Request,
  url: URL,
  state: InstanceState,
): Promise<Response | null> {
  if (url.pathname === "/_control/dm") {
    const body = (await request.json()) as { account: string; channel: string; user: string };
    const dms = state.dms.get(body.account) ?? [];
    dms.push({ channel: body.channel, user: body.user });
    state.dms.set(body.account, dms);
    return json({ ok: true });
  }
  if (url.pathname === "/_control/message") {
    const body = (await request.json()) as {
      account: string;
      channel: string;
      author: string;
      content: string;
      picture?: boolean;
    };
    const attachments = [];
    if (body.picture) {
      const bytes = new Uint8Array(await Bun.file(PICTURE).arrayBuffer());
      const id = snowflake(state);
      state.files.set(id, bytes);
      // A PNG's size is in its header.
      const header = new DataView(bytes.buffer);
      attachments.push({
        id,
        filename: "picture.png",
        size: bytes.length,
        content_type: "image/png",
        width: header.getUint32(16),
        height: header.getUint32(20),
      });
    }
    const message: Message = {
      id: snowflake(state),
      channel_id: body.channel,
      author: author(body.author),
      content: body.content,
      timestamp: new Date().toISOString(),
      edited_timestamp: null,
      attachments,
      reactions: [],
    };
    channelMessages(state, body.channel, body.account).push(message);
    return json({ ok: true, id: message.id });
  }
  return null;
}

/** An attachment's bytes, from the media route. */
export function media(state: InstanceState, url: URL): Response {
  const match = url.pathname.match(/^\/media\/attachments\/(\d+)\/(\d+)\/[^/]+$/);
  const bytes = match && state.files.get(match[2]);
  if (!bytes) return json({ code: "UNKNOWN_FILE", message: url.pathname }, 404);
  return new Response(bytes, { headers: { "content-type": "image/png" } });
}
