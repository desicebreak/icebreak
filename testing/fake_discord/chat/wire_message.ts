// How a message is put on the wire, and what announces it.
import { ALICE, GUILD, world } from "../base/config.ts";
import { userById, users } from "../base/users.ts";
import { iso, timeOf } from "../base/ids.ts";
import { wireUser } from "../base/looks.ts";
import { wireAttachment } from "./files.ts";
import { byId, guildOf, pollResultFields, post, privates, wirePoll, type Message } from "./messages.ts";
import { threads, wireThread } from "./threads.ts";
import { dispatch } from "../gateway/gateway.ts";
import { isAnimatedEmoji } from "../guild/expressions.ts";
import { IS_COMPONENTS_V2 } from "../app/posts_components.ts";
import { memberIn } from "../app/env.ts";
import { pins } from "../seed/history.ts";

export function wireMessage(message: Message, origin: string, nested = false): Record<string, unknown> {
  const mentions = message.mentions
    ? message.mentions.map(wireUser)
    : [...message.content.matchAll(/<@!?(\d+)>/g)]
        .map((match) => userById.get(match[1]!))
        .filter((user) => user !== undefined)
        .map(wireUser);
  // As Discord, only roles and @everyone that the author may mention count;
  // here, Bob and the bots may mention anything.
  const mayMention = message.author.id === users.bob.id || !!message.author.bot || !!world;
  const wire: Record<string, unknown> = {
    id: message.id,
    type: message.type,
    content: message.content,
    channel_id: message.channel,
    author: wireUser(message.author),
    attachments: message.files.map((file) => wireAttachment(file, origin)),
    embeds: message.embeds?.(origin) ?? [],
    mentions,
    mention_roles: mayMention ? [...message.content.matchAll(/<@&(\d+)>/g)].map((match) => match[1]) : [],
    pinned: pins.get(message.channel)?.some((pin) => pin.message === message) ?? false,
    mention_everyone: mayMention && /@(everyone|here)\b/.test(message.content),
    tts: false,
    timestamp: iso(timeOf(message.id)),
    edited_timestamp: message.edited ? iso(message.edited) : null,
    // HAS_THREAD, once a thread started from it; a forum post's first
    // message has the post's id, and isn't one.
    flags: (threads.has(message.id) && message.channel !== message.id ? 1 << 5 : 0) | (message.flags ?? 0),
    components: message.components?.(origin) ?? [],
  };
  if (message.webhook) wire.webhook_id = message.author.id;
  if (message.nonce) wire.nonce = message.nonce;
  if (message.interaction) {
    wire.application_id = message.interaction.application;
    wire.webhook_id = message.interaction.application;
    wire.interaction_metadata = {
      id: message.interaction.id,
      type: 2,
      name: message.interaction.name,
      command_type: message.interaction.type ?? 1,
      user: wireUser(users.alice),
      // A server install's owner is its server; "0" outside one.
      authorizing_integration_owners: { "0": guildOf(message.channel).guild_id ?? "0" },
    };
    const target = Object.values(users).find((user) => user.id === message.interaction?.targetUser);
    if (target) (wire.interaction_metadata as Record<string, unknown>).target_user = wireUser(target);
    if (message.interaction.targetMessage) (wire.interaction_metadata as Record<string, unknown>).target_message_id = message.interaction.targetMessage;
    // The deprecated object Discord still sends beside it.
    wire.interaction = { id: message.interaction.id, type: 2, name: message.interaction.name, user: wireUser(users.alice) };
  }
  if (message.stickers) wire.sticker_items = message.stickers;
  if (message.call) {
    wire.call = {
      participants: [...message.call.participants],
      ended_timestamp: message.call.ended ? iso(message.call.ended) : null,
    };
  }
  if (message.reactions.length) {
    wire.reactions = message.reactions.map((reaction) => ({
      emoji: {
        id: reaction.id,
        name: reaction.name,
        ...(isAnimatedEmoji(reaction.id) ? { animated: true } : {}),
      },
      count: reaction.users.size,
      count_details: { burst: 0, normal: reaction.users.size },
      burst_colors: [],
      me_burst: false,
      burst_me: false,
      me: reaction.users.has(ALICE),
      burst_count: 0,
    }));
  }
  if (message.poll) wire.poll = wirePoll(message.poll);
  const result = message.pollResult ? byId.get(message.pollResult) : undefined;
  if (result?.poll) {
    wire.message_reference = { type: 0, channel_id: result.channel, message_id: result.id, ...guildOf(result.channel) };
    wire.embeds = [{ type: "poll_result", fields: pollResultFields(result.poll) }];
  }
  const thread = threads.get(message.id);
  if (thread && !nested && message.channel !== message.id) wire.thread = wireThread(thread);
  if (message.starter && !nested) {
    const original = byId.get(message.starter);
    wire.message_reference = { type: 0, channel_id: original?.channel, message_id: message.starter, guild_id: GUILD };
    wire.referenced_message = original ? wireMessage(original, origin, true) : null;
  }
  if (message.notice) wire.message_reference = { type: 0, channel_id: message.notice, guild_id: GUILD };
  if (message.pinned) wire.message_reference = { type: 0, channel_id: message.channel, message_id: message.pinned, ...guildOf(message.channel) };
  const forwarded = message.forward ? byId.get(message.forward) : undefined;
  if (forwarded) {
    const original = wireMessage(forwarded, origin, true);
    wire.message_reference = { type: 1, channel_id: forwarded.channel, message_id: forwarded.id, ...guildOf(forwarded.channel) };
    // HAS_SNAPSHOT.
    wire.flags = (wire.flags as number) | 1 << 14;
    wire.message_snapshots = [{
      message: {
        type: original.type,
        content: original.content,
        timestamp: original.timestamp,
        edited_timestamp: original.edited_timestamp,
        mentions: original.mentions,
        mention_roles: original.mention_roles,
        attachments: original.attachments,
        embeds: original.embeds,
        flags: (original.flags as number) & IS_COMPONENTS_V2,
        components: original.components,
        ...(original.sticker_items ? { sticker_items: original.sticker_items } : {}),
      },
    }];
  }
  if (message.reply && !nested) {
    const original = byId.get(message.reply);
    wire.message_reference = {
      type: 0,
      channel_id: message.channel,
      message_id: message.reply,
      ...guildOf(message.channel),
    };
    if (!message.unlooked) wire.referenced_message = original ? wireMessage(original, origin, true) : null;
  }
  return wire;
}

/** Closes a poll: Discord sends its message again, finalized, then a notice. */
export function endPoll(message: Message, origin: string) {
  message.poll!.finalized = true;
  message.poll!.expiry = Math.min(message.poll!.expiry, Date.now());
  dispatch("MESSAGE_UPDATE", dispatched(message, origin));
  const notice = post(message.channel, message.author, "", Date.now(), { type: 46, pollResult: message.id });
  dispatch("MESSAGE_CREATE", dispatched(notice, origin));
}

/**
 * A message as the MESSAGE_UPDATE that brings its link previews carries it.
 * Discord's unfurler doesn't fetch the message a reply answers, so the update
 * leaves `referenced_message` out: its state is unknown, not deleted, which
 * only `null` means.
 */
export function previewUpdate(message: Message, origin: string) {
  const { referenced_message: _, ...update } = dispatched(message, origin) as Record<string, unknown>;
  return update;
}

/** A message as the gateway dispatches it: with the server and the author's member. */
export function dispatched(message: Message, origin: string) {
  if (privates.has(message.channel)) return wireMessage(message, origin);
  if (message.webhook) return { ...wireMessage(message, origin), ...guildOf(message.channel) };
  const { user: _, ...profile } = memberIn(guildOf(message.channel).guild_id, message.author);
  return { ...wireMessage(message, origin), ...guildOf(message.channel), member: profile };
}
