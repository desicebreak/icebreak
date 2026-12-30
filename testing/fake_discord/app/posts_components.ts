// Messages with components.
import { GENERAL } from "../base/config.ts";
import { users, type User } from "../base/users.ts";
import { snowflake } from "../base/ids.ts";
import { png } from "../base/images.ts";
import { addFile, wireAttachment, type File } from "../chat/files.ts";
import { messages, post, privates, wirePrivate, type Private } from "../chat/messages.ts";
import { dispatch } from "../gateway/gateway.ts";
import { proxied, statusBot } from "./external.ts";
import { dispatched } from "../chat/wire_message.ts";

// --- Components --------------------------------------------------------------

/** The message flag of a message made of components alone. */
export const IS_COMPONENTS_V2 = 1 << 15;

// Discord's own account, which writes notices in a DM of its own.
const discordSystem: User = { id: "643945264868098049", username: "discord", global_name: "Discord", avatar: null, bot: true };

const DM_SYSTEM = "1400000000000000127";

/** An attachment as a component's unfurled media item refers to it. */
function unfurled(file: File, origin: string) {
  const attachment = wireAttachment(file, origin);
  return {
    url: attachment.url,
    proxy_url: attachment.proxy_url,
    content_type: file.contentType,
    attachment_id: file.id,
    ...(file.width ? { width: file.width, height: file.height } : {}),
    loading_state: 2,
  };
}

export function postComponents(origin: string): string {
  const now = Date.now();
  if (!privates.has(DM_SYSTEM)) {
    const channel: Private = { type: 1, recipients: [discordSystem] };
    privates.set(DM_SYSTEM, channel);
    messages.set(DM_SYSTEM, []);
    dispatch("CHANNEL_CREATE", wirePrivate(DM_SYSTEM, channel, "objects"));
  }
  const notice = post(DM_SYSTEM, discordSystem, "", now, {
    flags: IS_COMPONENTS_V2,
    components: (origin) => [
      {
        type: 17, id: 1, accent_color: 0x5865f2,
        components: [
          { type: 10, id: 2, content: "# A new sign-in to your account\nWe noticed a sign-in from a new device. If it was you, there's nothing to do." },
          { type: 12, id: 3, items: [{ media: { ...proxied(origin, "notice-banner", 1200, 480), loading_state: 2 } }] },
          { type: 14, id: 4, divider: true, spacing: 1 },
          {
            type: 9, id: 5,
            components: [{ type: 10, id: 6, content: "**Linux · Icebreak**" }, { type: 10, id: 7, content: "Prague, Czechia" }],
            accessory: { type: 11, id: 8, media: { ...proxied(origin, "device", 160, 160), loading_state: 2 } },
          },
          {
            type: 9, id: 9,
            components: [{ type: 10, id: 10, content: "Not you? Change your password and turn on two-factor authentication." }],
            accessory: { type: 2, id: 11, style: 5, label: "Secure account", url: "https://discord.com/settings/account" },
          },
          { type: 14, id: 12, divider: false, spacing: 2 },
          { type: 10, id: 13, content: "-# Sent by Discord. We'll never ask for your password." },
          {
            type: 1, id: 14,
            components: [
              { type: 2, id: 15, style: 5, label: "Learn more", url: "https://support.discord.com/" },
              { type: 2, id: 16, style: 2, label: "It was me", custom_id: "dismiss", emoji: { name: "👍" } },
            ],
          },
        ],
      },
    ],
  });
  dispatch("MESSAGE_CREATE", dispatched(notice, origin));
  const deployed = post(GENERAL, statusBot, "Deploy **v2.4** finished.", now + 1, {
    components: () => [
      {
        type: 1, id: 1,
        components: [
          { type: 2, id: 2, style: 3, label: "Approve", custom_id: "ok" },
          { type: 2, id: 3, style: 4, label: "Roll back", custom_id: "fail" },
          { type: 2, id: 4, style: 2, label: "Retry", custom_id: "retry", disabled: true },
          { type: 2, id: 5, style: 5, label: "Logs", url: "https://example.com/logs" },
        ],
      },
      {
        type: 1, id: 6,
        components: [{
          type: 3, id: 7, custom_id: "environment", placeholder: "Pick an environment",
          options: [
            { label: "Staging", value: "staging", description: "staging.example.com", emoji: { name: "🧪" } },
            { label: "Production", value: "production", description: "example.com", emoji: { name: "🚀" } },
          ],
        }],
      },
      {
        type: 1, id: 8,
        components: [
          { type: 2, id: 9, style: 1, label: "Write notes", custom_id: "form" },
          { type: 2, id: 10, style: 2, label: "Check later", custom_id: "slow" },
          { type: 2, id: 11, style: 2, label: "Take survey", custom_id: "survey" },
        ],
      },
      {
        type: 1, id: 12,
        components: [{
          type: 3, id: 13, custom_id: "checks", placeholder: "Checks to run", min_values: 1, max_values: 3,
          options: [
            { label: "Unit tests", value: "unit", emoji: { name: "🧩" }, default: true },
            { label: "Screenshots", value: "screenshots", emoji: { name: "📸" } },
            { label: "Load test", value: "load", description: "Takes ten minutes", emoji: { name: "🏋️" } },
          ],
        }],
      },
    ],
  });
  dispatch("MESSAGE_CREATE", dispatched(deployed, origin));
  const shots = (["before.png", "after.png"] as const).map((filename, index) => {
    const tint = index ? [90, 200, 140] : [220, 110, 90];
    const draw = (w: number, h: number) => png(w, h, (x, y) => [tint[0]! * x / w, tint[1]!, tint[2]! * y / h, 255].map(Math.round));
    return addFile({ id: snowflake(now + 2, 1 + index), channel: GENERAL, filename, contentType: "image/png", data: draw(640, 400), width: 640, height: 400, draw });
  });
  const notes = addFile({
    id: snowflake(now + 2, 3), channel: GENERAL, filename: "release-notes.txt", contentType: "text/plain",
    data: new TextEncoder().encode("Faster start, fewer bugs.\n"),
  });
  const report = post(GENERAL, statusBot, "", now + 2, {
    files: [...shots, notes],
    flags: IS_COMPONENTS_V2,
    components: (origin) => [
      { type: 10, id: 1, content: "## Release report\nScreens before and after, and the notes." },
      { type: 12, id: 2, items: shots.map((shot) => ({ media: unfurled(shot, origin) })) },
      { type: 13, id: 3, file: unfurled(notes, origin), name: notes.filename, size: notes.data.length },
    ],
  });
  dispatch("MESSAGE_CREATE", dispatched(report, origin));
  return notice.id;
}

/**
 * Status Bot shows a post from another site in `from`, as link bots do: text in
 * Markdown with custom emoji, a picture, a small line under a divider and
 * buttons with emoji. Carol forwards it to `to`. Answers with the forward's id.
 */
export function postForwardedCard(origin: string, from: string, to: string): string {
  const now = Date.now();
  const draw = (w: number, h: number) => png(w, h, (x, y) => [70 + 90 * x / w, 90, 160 + 80 * y / h, 255].map(Math.round));
  const picture = addFile({
    id: snowflake(now, 1), channel: from, filename: "chart.png", contentType: "image/png",
    data: draw(640, 360), width: 640, height: 360, draw,
  });
  const vote = (id: number, name: string, emoji: string, count: string) => (
    { type: 2, id, style: 2, label: count, custom_id: name, emoji: { name, id: emoji } }
  );
  const card = post(from, statusBot, "", now - 26 * 3600 * 1000, {
    files: [picture],
    flags: IS_COMPONENTS_V2,
    components: (origin) => [
      { type: 10, id: 1, content: "**Weather Desk <:verified:1400000000000000901> ([@weatherdesk](https://example.com/weatherdesk))**\nStorm season starts early 🌩️\n\n📖 https://example.com/storms" },
      { type: 12, id: 2, items: [{ media: unfurled(picture, origin) }] },
      { type: 14, id: 3, divider: true, spacing: 1 },
      { type: 10, id: 4, content: "💬 18  🔁 38  ❤️ 429\n-# <:site:1400000000000000902> • 18 hours ago • [Link](https://example.com/post/1)" },
      {
        type: 1, id: 5,
        components: [
          vote(6, "upvote", "1400000000000000903", "3"),
          vote(7, "downvote", "1400000000000000904", "0"),
          { type: 2, id: 8, style: 4, label: "Report", custom_id: "report" },
        ],
      },
    ],
  });
  dispatch("MESSAGE_CREATE", dispatched(card, origin));
  const forward = post(to, users.carol, "", now, { forward: card.id });
  dispatch("MESSAGE_CREATE", dispatched(forward, origin));
  return forward.id;
}
