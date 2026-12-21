// Apps' slash commands, their index and their answers.
import { FORUM, GUILD } from "../base/config.ts";
import { users } from "../base/users.ts";
import { json } from "../base/http.ts";
import { byId, messages, nextId, privates, type Message } from "../chat/messages.ts";
import { dispatch } from "../gateway/gateway.ts";
import { EPHEMERAL, LOADING } from "./interactions.ts";
import { statusBot } from "./external.ts";
import { dispatched, wireMessage } from "../chat/wire_message.ts";

// --- Commands ---
/** Each command index Alice fetched, by its resource (`guilds/{id}`,
 *  `channels/{id}` or `users/@me`), oldest first, for
 *  GET /_control/command-index-fetches. */
export const commandIndexFetches: string[] = [];

/** The ids of Status Bot's commands, by name, for the interactions they
 *  start. */
const STATUS_COMMANDS = {
  ping: "1400000000000000700", echo: "1400000000000000701", pick: "1400000000000000702",
  find: "1400000000000000703", upload: "1400000000000000704", admin: "1400000000000000705",
  config: "1400000000000000706", quote: "1400000000000000707", wave: "1400000000000000708",
} as const;

/** Notes, an app Alice installed for herself, and its one command. */
const NOTES_APP = "1400000000000000710";

const NOTE_COMMAND = "1400000000000000711";

// The server's index's version, which /_control/commands-changed moves on.
export let serverCommandsVersion = 1400000000000000720n;
export function setServerCommandsVersion<T extends typeof serverCommandsVersion>(value: T): T {
  serverCommandsVersion = value;
  return value;
}

const COMMANDS_VERSION = "1400000000000000720";

/** A command as an index lists it, the server's or Alice's own. */
function indexCommand(id: string, application: string, type: number, name: string, description: string, extra: Record<string, unknown> = {}) {
  return {
    id, type, application_id: application, version: COMMANDS_VERSION, name, name_default: name,
    description, description_default: description, default_member_permissions: null, nsfw: false,
    integration_types: [0], contexts: null, ...extra,
  };
}

/** "Server"'s command index: Status Bot's, as GET /guilds/{id}/application-command-index
 *  gives it. Its commands are off in #ideas. */
function serverCommandIndex() {
  const app = statusBot.id;
  const option = (type: number, name: string, description: string, extra: Record<string, unknown> = {}) => ({ type, name, description, ...extra });
  return {
    applications: [{
      id: app, name: "Status Bot", description: "Posts deploys.", icon: null, bot_id: app, flags: "0",
      bot: { id: app, username: statusBot.username, global_name: statusBot.global_name, avatar: null, discriminator: "0", bot: true },
      permissions: { channels: { [FORUM]: false } },
    }],
    application_commands: [
      indexCommand(STATUS_COMMANDS.ping, app, 1, "ping", "Checks that Status Bot is up."),
      indexCommand(STATUS_COMMANDS.echo, app, 1, "echo", "Says it back.", { options: [
        option(3, "text", "What to say", { required: true }),
        option(4, "times", "How many times", { min_value: 1, max_value: 5 }),
      ] }),
      indexCommand(STATUS_COMMANDS.pick, app, 1, "pick", "Picks a colour.", { options: [
        option(3, "colour", "Which colour", { required: true, choices: [
          { name: "Red", value: "red" }, { name: "Green", value: "green" }, { name: "Blue", value: "blue" },
        ] }),
      ] }),
      indexCommand(STATUS_COMMANDS.find, app, 1, "find", "Finds a deploy.", { options: [
        option(3, "query", "What to look for", { required: true, autocomplete: true }),
      ] }),
      indexCommand(STATUS_COMMANDS.upload, app, 1, "upload", "Attaches a build log.", { options: [
        option(11, "file", "The log", { required: true }),
      ] }),
      // Administrators only, which Alice isn't.
      indexCommand(STATUS_COMMANDS.admin, app, 1, "admin", "Changes Status Bot's setup.", { default_member_permissions: "8" }),
      indexCommand(STATUS_COMMANDS.config, app, 1, "config", "Status Bot's settings.", { options: [
        option(1, "set", "Changes a setting", { options: [
          option(3, "key", "Which setting", { required: true }), option(3, "value", "Its new value", { required: true }),
        ] }),
        option(1, "get", "Shows a setting", { options: [option(3, "key", "Which setting", { required: true })] }),
      ] }),
      indexCommand(STATUS_COMMANDS.quote, app, 3, "Quote", ""),
      indexCommand(STATUS_COMMANDS.wave, app, 2, "Wave", ""),
    ],
    version: String(serverCommandsVersion),
  };
}

/** Alice's own command index, GET /users/@me/application-command-index:
 *  Notes, installed for her, whose /note works anywhere. */
function ownCommandIndex() {
  return {
    applications: [{ id: NOTES_APP, name: "Notes", description: "Keeps notes.", icon: null, bot_id: NOTES_APP, flags: "0" }],
    application_commands: [
      indexCommand(NOTE_COMMAND, NOTES_APP, 1, "note", "Keeps a note.", {
        integration_types: [1], contexts: [0, 1, 2],
        options: [{ type: 3, name: "text", description: "The note", required: true }],
      }),
    ],
    version: COMMANDS_VERSION,
  };
}

/** A command index Alice asked for, or null for a path that isn't one: a
 *  server's (Status Bot's in "Server", none elsewhere), a DM's or group
 *  DM's (none: no bot is in one), or her own. */
export function commandIndexRoute(method: string, path: string): Response | null {
  const m = path.match(/^\/(guilds\/\d+|channels\/\d+|users\/@me)\/application-command-index$/);
  if (method !== "GET" || !m) return null;
  const resource = m[1]!;
  commandIndexFetches.push(resource);
  const none = { applications: [], application_commands: [], version: "0" };
  if (resource === "users/@me") return json(ownCommandIndex());
  const [kind, id] = resource.split("/") as [string, string];
  if (kind === "guilds") return json(id === GUILD ? serverCommandIndex() : none);
  // Only a DM or group DM has one; Discord refuses a server's channel.
  if (!privates.has(id)) return json({ message: "Invalid Form Body", code: 50035 }, 400);
  return json(none);
}

/** The file indexes an interaction's data names: its attachment options'
 *  values and its file uploads' values. */
export function fileIndexes(data: any): unknown[] {
  const options = (list: any[] | undefined): unknown[] =>
    (list ?? []).flatMap((option) => option.type === 11 ? [option.value] : options(option.options));
  const uploads = (data?.components ?? [])
    .map((row: any) => row.component ?? row.components?.[0])
    .filter((field: any) => field?.type === 19)
    .flatMap((field: any) => field.values ?? []);
  return [...options(data?.options), ...uploads];
}

/** The value of option `name` among `options`, looking into a subcommand. */
function optionValue(options: any[] | undefined, name: string): unknown {
  for (const option of options ?? []) {
    if (option.name === name && option.value !== undefined) return option.value;
    const nested = optionValue(option.options, name);
    if (nested !== undefined) return nested;
  }
  return undefined;
}

/** Status Bot's answer to Alice's command, by its name: see the header. */
export function answerCommand(body: any, id: string, origin: string, files: Map<string, Blob>) {
  const nonce = body.nonce;
  const name: string = body.data?.name ?? "";
  const options = body.data?.options ?? [];
  // The answer names the command with its subcommand group and subcommand
  // (option types 2 and 1), as Discord's does.
  let used = name;
  for (let level = options; level?.[0]?.type === 1 || level?.[0]?.type === 2; level = level[0].options) {
    used += ` ${level[0].name}`;
  }
  const reply = (content: string, flags = 0): Message => {
    const message: Message = {
      id: nextId(Date.now()), channel: body.channel_id, author: statusBot, content, type: 20,
      files: [], reactions: [], flags, interaction: { id, name: used, application: statusBot.id },
    };
    // An ephemeral answer goes to Alice's session alone, never in history.
    if (!(flags & EPHEMERAL)) {
      messages.get(message.channel)?.push(message);
      byId.set(message.id, message);
    }
    return message;
  };
  const kind: number = body.data?.type ?? 1;
  if (kind !== 1) {
    answerMenuCommand(body, id, origin, reply);
    return;
  }
  switch (name) {
    case "echo": {
      // Deferred: "is thinking…" first, then the answer.
      dispatch("INTERACTION_SUCCESS", { id, nonce });
      const message = reply("", LOADING);
      dispatch("MESSAGE_CREATE", dispatched(message, origin));
      setTimeout(() => {
        const text = String(optionValue(options, "text") ?? "");
        const times = Number(optionValue(options, "times") ?? 1);
        message.content = Array(times).fill(text).join(" ");
        message.flags = 0;
        message.edited = Date.now();
        dispatch("MESSAGE_UPDATE", dispatched(message, origin));
      }, 1000);
      return;
    }
    case "upload": {
      const index = String(optionValue(options, "file") ?? "");
      const attachment = (body.data?.attachments ?? []).find((file: any) => file.id === index);
      const file = files.get(index);
      if (!attachment || !file) {
        dispatch("INTERACTION_FAILURE", { id, nonce, reason_code: 1 });
        return;
      }
      dispatch("INTERACTION_SUCCESS", { id, nonce });
      dispatch("MESSAGE_CREATE", dispatched(reply(`Got ${attachment.filename} (${file.size} bytes)`), origin));
      return;
    }
    case "secret": {
      dispatch("INTERACTION_SUCCESS", { id, nonce });
      dispatch("MESSAGE_CREATE", wireMessage(reply("Only you can see this one.", EPHEMERAL), origin));
      return;
    }
    case "ping":
      dispatch("INTERACTION_SUCCESS", { id, nonce });
      dispatch("MESSAGE_CREATE", dispatched(reply("Pong!"), origin));
      return;
    default:
      dispatch("INTERACTION_SUCCESS", { id, nonce });
      dispatch("MESSAGE_CREATE", dispatched(reply(`Ran /${name}.`), origin));
  }
}

/** Status Bot's answer to Alice's message command Quote or user command
 *  Wave, a type 23 message: see the header. `reply` makes its message. */
function answerMenuCommand(body: any, id: string, origin: string, reply: (content: string) => Message) {
  const nonce = body.nonce;
  const kind: number = body.data.type;
  const target: string | undefined = body.data.target_id;
  // A context-menu command has its target and no options: an empty list,
  // as Discord's client sends it.
  const quoted = kind === 3 && target ? byId.get(target) : undefined;
  const person = kind === 2 && target ? Object.values(users).find((user) => user.id === target) : undefined;
  if (!Array.isArray(body.data.options) || body.data.options.length > 0 || (kind === 3 && quoted?.channel !== body.channel_id) || (kind === 2 && !person)) {
    dispatch("INTERACTION_FAILURE", { id, nonce, reason_code: 1 });
    return;
  }
  dispatch("INTERACTION_SUCCESS", { id, nonce });
  const message = quoted
    ? reply(`> ${quoted.content}\n— <@${quoted.author.id}>`)
    : reply(`👋 <@${target}>`);
  message.type = 23;
  message.interaction = { ...message.interaction!, type: kind, ...(quoted ? { targetMessage: quoted.id } : { targetUser: target }) };
  if (quoted) message.reply = quoted.id;
  dispatch("MESSAGE_CREATE", dispatched(message, origin));
}

/** Status Bot's choices for the option Alice is typing, which start with
 *  what she typed; "sl" answers a second late. */
export function answerAutocomplete(body: any) {
  const focused = (function find(options: any[] | undefined): any {
    for (const option of options ?? []) {
      if (option.focused) return option;
      const nested = find(option.options);
      if (nested) return nested;
    }
  })(body.data?.options);
  const typed = String(focused?.value ?? "").toLowerCase();
  const choices = ["staging", "production", "status", "slack"]
    .filter((choice) => choice.startsWith(typed))
    .map((choice) => ({ name: choice, value: choice }));
  setTimeout(() => dispatch("APPLICATION_COMMAND_AUTOCOMPLETE_RESPONSE", { nonce: body.nonce, choices }), typed === "sl" ? 1000 : 0);
}
