// Controls that report what tests ask about, and those for forums, polls and servers.
import { ALICE, CREW, DM_BOB, EMOJI_TALK, FORUM, GENERAL, GUILD, LOUNGE, MODS } from "../base/config.ts";
import { users } from "../base/users.ts";
import { savedRequests } from "../api/saved_messages.ts";
import { wireUser } from "../base/looks.ts";
import { member } from "../chat/members.ts";
import { byId, messages, post, type Poll } from "../chat/messages.ts";
import { wireThread } from "../chat/threads.ts";
import { FEATURE, forumRequiresTag, makePost, setForumRequiresTag } from "../chat/forum.ts";
import {
  connectionChanges,
  connections,
  memberVerifications,
  onboardingResponses,
  polls,
  pollVotes,
  postDataRequests,
  reactorPages,
  reactorRemovals,
  threadCreates,
  threadMemberRequests,
  threadSearches,
} from "../chat/request_logs.ts";
import { dispatch } from "../gateway/gateway.ts";
import { SERVER_ROLES, serverRoles } from "../guild/permissions.ts";
import { channelMoves, groupLeaves, leftServer, relationshipChanges } from "../guild/channels.ts";
import { expressions, SERVER_EMOJIS, topEmojiAsks } from "../guild/expressions.ts";
import { mfa, resetGuild, serverSettings } from "../guild/guild.ts";
import { managing } from "../guild/managing.ts";
import { inviteCaptcha, inviteForm, setInviteCaptcha, setInviteForm } from "../gateway/remote_auth.ts";
import { interactionsSent } from "../app/interactions.ts";
import { commandIndexFetches, serverCommandsVersion, setServerCommandsVersion } from "../app/commands.ts";
import {
  eventInterest,
  giftRedeems,
  inviteJoins,
  invites,
  oauthAuthorizations,
} from "../app/invites_events.ts";
import { acks, manualAcks, typed } from "./diagnostics.ts";
import { dispatched } from "../chat/wire_message.ts";
import { refuseReports, reports } from "../api/reporting.ts";
import { searches } from "../chat/search.ts";
import { rejoin } from "../guild/channel_list.ts";
import { guild } from "../guild/guild_wire.ts";
import { changeMembers } from "../guild/member_list.ts";
import { plans } from "../seed/threads.ts";

export async function inspectControls(req: Request, path: string, origin: string, url: URL): Promise<Response | null> {
  if (req.method === "GET" && path === "/_control/reports") {
    return Response.json(reports);
  }
  if (req.method === "POST" && path === "/_control/report-refuse") {
    refuseReports(Number(url.searchParams.get("count") ?? 1));
    return Response.json({});
  }
  if (req.method === "GET" && path === "/_control/reactor-pages") {
    return Response.json(reactorPages);
  }
  if (req.method === "GET" && path === "/_control/reactor-removals") {
    return Response.json(reactorRemovals);
  }
  if (req.method === "GET" && path === "/_control/saved-messages") {
    return Response.json(savedRequests);
  }
  if (req.method === "GET" && path === "/_control/top-emoji-asks") {
    return Response.json(topEmojiAsks);
  }
  if (req.method === "GET" && path === "/_control/searches") {
    return Response.json(searches);
  }
  if (req.method === "GET" && path === "/_control/thread-searches") {
    return Response.json(threadSearches);
  }
  // POST /_control/connection {"type": "twitch", "id": "1", "name": "alice_live"}
  // links another account to Alice's.
  if (req.method === "POST" && path === "/_control/connection") {
    connections.push({ verified: true, visibility: 0, show_activity: false, revoked: false, integrations: [], ...await req.json() as object });
    return Response.json(connections);
  }
  if (req.method === "GET" && path === "/_control/connection-changes") {
    return Response.json(connectionChanges);
  }
  if (req.method === "GET" && path === "/_control/onboarding-responses") {
    return Response.json(onboardingResponses);
  }
  if (req.method === "GET" && path === "/_control/member-verifications") {
    return Response.json(memberVerifications);
  }
  if (req.method === "GET" && path === "/_control/thread-creates") {
    return Response.json(threadCreates);
  }
  if (req.method === "GET" && path === "/_control/thread-members") {
    return Response.json(threadMemberRequests);
  }
  if (req.method === "GET" && path === "/_control/post-data") {
    return Response.json(postDataRequests);
  }
  // Carol posts in #ideas, as Discord tells of a new post: THREAD_CREATE,
  // then its first message.
  if (req.method === "POST" && path === "/_control/forum-require-tag") {
    setForumRequiresTag(!url.searchParams.has("off"));
    dispatch("CHANNEL_UPDATE", guild().channels.find((channel) => channel.id === FORUM));
    return new Response(`#ideas ${forumRequiresTag ? "requires" : "doesn't require"} a tag\n`);
  }
  if (req.method === "POST" && path === "/_control/forum-post") {
    const now = Date.now();
    const thread = makePost("Emoji picker search", users.carol, now, "Searching emoji by keyword would help.", { tags: [FEATURE] });
    const { member: _member, ...wire } = wireThread(thread) as Record<string, unknown>;
    dispatch("THREAD_CREATE", { ...wire, newly_created: true });
    dispatch("MESSAGE_CREATE", dispatched(byId.get(thread.id)!, url.origin));
    return Response.json(thread.id);
  }
  if (req.method === "POST" && path === "/_control/thread-archive") {
    plans.archived = !url.searchParams.has("open");
    plans.archiveChanged = Date.now();
    dispatch("THREAD_UPDATE", wireThread(plans));
    return new Response("ok\n");
  }
  // Plans goes quiet in ?in milliseconds, as if opened again an hour ago
  // with an hour's archive duration, though Discord doesn't archive it;
  // ?reset opens it again for its three days.
  if (req.method === "POST" && path === "/_control/thread-quiet") {
    const reset = url.searchParams.has("reset");
    plans.autoArchive = reset ? 4320 : 60;
    plans.archiveChanged = reset ? Date.now() : Date.now() - 3_600_000 + Number(url.searchParams.get("in") ?? 0);
    dispatch("THREAD_UPDATE", wireThread(plans));
    return new Response("ok\n");
  }
  if (req.method === "POST" && path === "/_control/mention") {
    const message = post(GENERAL, users.bob, `<@${users.alice.id}> are you in for co-op tonight?`, Date.now());
    dispatch("MESSAGE_CREATE", dispatched(message, origin));
    return new Response("Bob mentioned Alice\n");
  }
  if (req.method === "POST" && path === "/_control/mentions") {
    const now = Date.now();
    let alices = messages.get(GENERAL)!.findLast((message) => message.author.id === ALICE);
    if (!alices) {
      alices = post(GENERAL, users.alice, "I'll bring the map", now - 1000);
      dispatch("MESSAGE_CREATE", dispatched(alices, origin));
    }
    const said = [
      `<@${ALICE}> can you check the route?`,
      `<@&${CREW}> meet at the bridge at nine`,
      "@everyone the ferry is cancelled",
      "@here anyone still online?",
      "",
      `<@&${MODS}> please pin the plan`,
      "See you all there",
    ];
    said.forEach((content, index) => {
      const message = post(GENERAL, users.bob, content || "Good idea, bring the big one", now + index, content ? {} : { reply: alices!.id });
      dispatch("MESSAGE_CREATE", dispatched(message, origin));
    });
    return new Response("Bob mentioned Alice\n");
  }
  if (req.method === "POST" && path === "/_control/lounge-chat") {
    const now = Date.now();
    for (const [index, content] of ["Who's up for a round?", `<@${ALICE}> hop in when you can`].entries()) {
      const message = post(LOUNGE, users.bob, content, now + index);
      dispatch("MESSAGE_CREATE", dispatched(message, origin));
    }
    return new Response("Bob wrote in the Lounge's chat\n");
  }
  if (req.method === "POST" && path === "/_control/typing") {
    const dm = url.searchParams.has("dm");
    dispatch("TYPING_START", {
      channel_id: dm ? DM_BOB : GENERAL,
      ...(dm ? {} : { guild_id: GUILD, member: member(users.bob) }),
      user_id: users.bob.id,
      timestamp: Math.floor(Date.now() / 1000),
    });
    return new Response("Bob is typing\n");
  }
  if (req.method === "POST" && path === "/_control/react") {
    const message = messages.get(GENERAL)!.at(-1)!;
    let reaction = message.reactions.find((r) => r.name === "🎉" && r.id === null);
    if (!reaction) message.reactions.push((reaction = { name: "🎉", id: null, users: new Set() }));
    const add = !reaction.users.has(users.carol.id);
    if (add) reaction.users.add(users.carol.id);
    else reaction.users.delete(users.carol.id);
    if (reaction.users.size === 0) message.reactions.splice(message.reactions.indexOf(reaction), 1);
    dispatch(add ? "MESSAGE_REACTION_ADD" : "MESSAGE_REACTION_REMOVE", {
      user_id: users.carol.id,
      channel_id: GENERAL,
      message_id: message.id,
      guild_id: GUILD,
      emoji: { id: null, name: "🎉" },
      burst: false,
      type: 0,
      ...(add ? { member: member(users.carol), message_author_id: message.author.id } : {}),
    });
    return new Response(add ? "Carol reacted\n" : "Carol took her reaction back\n");
  }
  if (req.method === "POST" && path === "/_control/poll") {
    const now = Date.now();
    const closed = url.searchParams.has("closed");
    const poll: Poll = {
      question: "Where should we eat after the ferry?",
      answers: [
        { id: 1, text: "Pizza by the harbour", emoji: { id: null, name: "🍕" } },
        { id: 2, text: "Ramen", emoji: { id: null, name: "🍜" } },
        { id: 3, text: "Wherever the talk is", emoji: { id: EMOJI_TALK, name: "talk" } },
        { id: 4, text: "Home, I'm tired" },
      ],
      expiry: closed ? now - 60_000 : now + 24 * 3_600_000,
      multiselect: url.searchParams.has("multi"),
      votes: new Map([
        [1, new Set([users.carol.id])],
        [2, new Set([users.dave.id, users.bob.id])],
      ]),
      finalized: closed,
    };
    const author = url.searchParams.has("alice") ? users.alice : users.bob;
    const message = post(GENERAL, author, "", now, { poll });
    dispatch("MESSAGE_CREATE", dispatched(message, origin));
    if (closed) {
      const notice = post(GENERAL, author, "", now + 1, { type: 46, pollResult: message.id });
      dispatch("MESSAGE_CREATE", dispatched(notice, origin));
    }
    return new Response(`${message.id}\n`);
  }
  if (req.method === "POST" && path === "/_control/poll-vote") {
    const message = messages.get(GENERAL)!.findLast((message) => message.poll);
    const answer = Number(url.searchParams.get("answer") ?? 1);
    if (!message?.poll?.answers.some((known) => known.id === answer)) return new Response("No such poll answer\n", { status: 400 });
    const voters = message.poll.votes.get(answer) ?? new Set<string>();
    message.poll.votes.set(answer, voters);
    const add = !voters.has(users.carol.id);
    if (add) voters.add(users.carol.id);
    else voters.delete(users.carol.id);
    dispatch(add ? "MESSAGE_POLL_VOTE_ADD" : "MESSAGE_POLL_VOTE_REMOVE", {
      user_id: users.carol.id,
      channel_id: GENERAL,
      message_id: message.id,
      guild_id: GUILD,
      answer_id: answer,
    });
    return new Response(add ? "Carol voted\n" : "Carol took her vote back\n");
  }
  if (req.method === "GET" && path === "/_control/poll-votes") {
    return Response.json(pollVotes);
  }
  if (req.method === "GET" && path === "/_control/polls") {
    return Response.json(polls);
  }
  if (req.method === "GET" && path === "/_control/typed") {
    return Response.json(typed);
  }
  if (req.method === "GET" && path === "/_control/acks") {
    return Response.json(acks);
  }
  if (req.method === "GET" && path === "/_control/manual-acks") {
    return Response.json(manualAcks);
  }
  if (req.method === "GET" && path === "/_control/invites") {
    return Response.json(invites);
  }
  if (req.method === "GET" && path === "/_control/channel-moves") {
    return Response.json(channelMoves);
  }
  if (req.method === "GET" && path === "/_control/group-leaves") {
    return Response.json(groupLeaves);
  }
  if (req.method === "GET" && path === "/_control/relationship-changes") {
    return Response.json(relationshipChanges);
  }
  if (req.method === "GET" && path === "/_control/invite-joins") {
    return Response.json(inviteJoins);
  }
  if (req.method === "GET" && path === "/_control/event-interest") {
    return Response.json(eventInterest);
  }
  if (req.method === "GET" && path === "/_control/gift-redeems") {
    return Response.json(giftRedeems);
  }
  if (req.method === "GET" && path === "/_control/interactions") {
    return Response.json(interactionsSent);
  }
  if (req.method === "GET" && path === "/_control/command-index-fetches") {
    return Response.json(commandIndexFetches);
  }
  if (req.method === "POST" && path === "/_control/commands-changed") {
    setServerCommandsVersion(serverCommandsVersion + (1n));
    dispatch("GUILD_APPLICATION_COMMAND_INDEX_UPDATE", { guild_id: GUILD, version: String(serverCommandsVersion) });
    return new Response("Server's commands changed\n");
  }
  if (req.method === "GET" && path === "/_control/oauth-authorizations") {
    return Response.json(oauthAuthorizations);
  }
  if (req.method === "POST" && path === "/_control/mfa") {
    if (url.searchParams.has("off")) {
      mfa.on = false;
      return new Response("Discord no longer asks for 2FA\n");
    }
    const body: any = await req.json().catch(() => ({}));
    mfa.on = true;
    if (Array.isArray(body.methods)) mfa.methods = body.methods.map(String);
    if (typeof body.code === "string") mfa.code = body.code;
    return new Response(`Discord asks for 2FA by ${mfa.methods.join(", ")}\n`);
  }
  if (req.method === "GET" && path === "/_control/mfa") {
    return Response.json(mfa.tried);
  }
  if (req.method === "POST" && path === "/_control/roles-reset") {
    changeMembers(() => {
      for (const role of serverRoles) {
        if (!SERVER_ROLES().some((known) => known.id === role.id)) dispatch("GUILD_ROLE_DELETE", { guild_id: GUILD, role_id: role.id });
      }
      serverRoles.splice(0, serverRoles.length, ...SERVER_ROLES());
      for (const role of serverRoles) dispatch("GUILD_ROLE_UPDATE", { guild_id: GUILD, role });
    });
    return new Response("roles as they were\n");
  }
  if (req.method === "POST" && path === "/_control/guild") {
    const body: any = await req.json().catch(() => ({}));
    if (typeof body.premium_tier === "number") serverSettings.premium_tier = body.premium_tier;
    if (Array.isArray(body.features)) serverSettings.features = body.features.map(String);
    if (typeof body.visibility === "number") serverSettings.visibility = body.visibility;
    if (typeof body.owner === "string") serverSettings.owner = body.owner;
    if (typeof body.alice_mfa === "boolean") {
      serverSettings.alice_mfa = body.alice_mfa;
      dispatch("USER_UPDATE", { ...wireUser(users.alice), mfa_enabled: body.alice_mfa });
    }
    const { properties } = guild();
    dispatch("GUILD_UPDATE", { ...properties, roles: serverRoles, emojis: guild().emojis });
    return new Response(`Server is at boost level ${serverSettings.premium_tier}\n`);
  }
  if (req.method === "POST" && path === "/_control/template-dirty") {
    if (managing.template) managing.template.is_dirty = true;
    return new Response("the template is behind Server\n");
  }
  if (req.method === "POST" && path === "/_control/guild-reset") {
    const hadMfa = serverSettings.alice_mfa;
    const hadStickers = expressions.stickers.length > 0;
    const hadEmojis = JSON.stringify(expressions.emojis) !== JSON.stringify(SERVER_EMOJIS());
    resetGuild();
    if (hadStickers) dispatch("GUILD_STICKERS_UPDATE", { guild_id: GUILD, stickers: [] });
    if (hadEmojis) dispatch("GUILD_EMOJIS_UPDATE", { guild_id: GUILD, emojis: guild().emojis });
    if (hadMfa) dispatch("USER_UPDATE", { ...wireUser(users.alice), mfa_enabled: false });
    const { properties } = guild();
    dispatch("GUILD_UPDATE", { ...properties, roles: serverRoles, emojis: guild().emojis });
    return new Response("Server is as it started\n");
  }
  if (req.method === "POST" && path === "/_control/invite-captcha") {
    setInviteCaptcha(true);
    return new Response("the next join by an invite asks for a captcha\n");
  }
  if (req.method === "POST" && path === "/_control/invite-form") {
    setInviteForm(true);
    return new Response("the next join by an invite has a form to fill in\n");
  }
  if (req.method === "POST" && path === "/_control/rejoin") {
    if (!leftServer) return new Response("Alice is in Server\n", { status: 400 });
    rejoin();
    return new Response("Alice joined Server again\n");
  }

  return null;
}
