// Logging out, settings, GIFs, relationships and notes.
import { ALICE, env } from "../base/config.ts";
import {
  FRIEND_ACCEPT_MS,
  ignored,
  nicknames,
  noteReads,
  notes,
  relationships,
  setNoteReads,
  strangerRequests,
  strangers,
  userById,
  users,
  wireRelationship,
  type User,
} from "../base/users.ts";
import {
  mergeSettings,
  rejectSettings,
  setRejectSettings,
  setSettings,
  setSettingsReads,
  settings,
  settingsReads,
  settingsWrites,
} from "../base/settings.ts";
import { wireUser } from "../base/looks.ts";
import { empty, json, notFound } from "../base/http.ts";
import { dispatch } from "../gateway/gateway.ts";
import { relationshipChanges } from "../guild/channels.ts";
import { applications } from "../guild/presence.ts";
import { logouts, setLogouts } from "../gateway/remote_auth.ts";
import { gifCatalog, gifCategories, gifSelects, gifsFor, wireGif } from "../app/gifs.ts";
import { favoriteGifs, frecencySettings, mergeProto, setFrecencySettings } from "../app/frecency.ts";
import { guildChannels } from "../guild/channel_list.ts";
import { feedEntries, feedFetches } from "../guild/member_list.ts";

export async function accountRoutes(req: Request, path: string, origin: string, url: URL, method: string, login: string | null, where: () => string | undefined): Promise<Response | null> {
  let m: RegExpMatchArray | null;

  // Signing out ends the session; the fake counts them.
  if (method === "POST" && path === "/auth/logout") {
    setLogouts(logouts + 1);
    return empty();
  }

  // Alice's settings: Icebreak changes the status, the custom status, the
  // soundboard's volume or the join sounds, which every session hears of.
  // Each top-level field sent replaces hers whole, as on Discord.
  if (method === "GET" && path === "/content-inventory/users/@me") {
    feedFetches.push(url.searchParams.get("refresh_token"));
    return json({
      request_id: "fake-feed",
      refresh_token: "fake-feed-token",
      wait_ms_until_next_fetch: 300_000,
      entries: env ? [] : feedEntries(url.origin).map((content) => ({ content })),
    });
  }
  // How much Alice uses each channel: the further down, the more.
  if (method === "GET" && path === "/users/@me/affinities/channels") {
    return json({ channel_affinities: guildChannels().map((channel: any, at: number) => ({ channel_id: channel.id, affinity: (at + 1) / 100 })) });
  }
  if (method === "GET" && path === "/users/@me/settings-proto/1") {
    setSettingsReads(settingsReads + 1);
    return json({ settings });
  }
  if (method === "PATCH" && path === "/users/@me/settings-proto/1") {
    const body: any = await req.json().catch(() => ({}));
    if (typeof body.settings !== "string") return json({ message: "Invalid Form Body", code: 50035 }, 400);
    settingsWrites.push(body.settings);
    if (rejectSettings) {
      setRejectSettings(false);
      return json({ message: "Missing Access", code: 50001 }, 403);
    }
    setSettings(mergeSettings(settings, body.settings));
    dispatch("USER_SETTINGS_PROTO_UPDATE", { settings: { type: 1, proto: body.settings }, partial: true });
    return json({ settings });
  }

  // The second settings: favourite GIFs and sounds.
  if (method === "GET" && path === "/users/@me/settings-proto/2") {
    return json({ settings: frecencySettings ?? setFrecencySettings(favoriteGifs(origin)) });
  }
  if (method === "PATCH" && path === "/users/@me/settings-proto/2") {
    const body: any = await req.json().catch(() => ({}));
    if (typeof body.settings !== "string") return json({ message: "Invalid Form Body", code: 50035 }, 400);
    // Each field the PATCH carries takes the place of the one kept; the rest
    // stay, as a save of the favourite emoji leaves the GIFs.
    setFrecencySettings(mergeProto(frecencySettings ?? setFrecencySettings(favoriteGifs(origin)), body.settings));
    dispatch("USER_SETTINGS_PROTO_UPDATE", { settings: { type: 2, proto: body.settings }, partial: true });
    return json({ settings: frecencySettings });
  }

  // The GIF picker's searches.
  if (method === "GET" && path === "/gifs/trending") {
    return json({
      categories: gifCategories.map((name) => ({ name, src: wireGif(gifsFor(name)[0]!, origin).src })),
      gifs: [wireGif(gifCatalog[5]!, origin)],
    });
  }
  if (method === "GET" && path === "/gifs/trending-gifs") {
    return json(gifCatalog.map((gif) => wireGif(gif, origin)));
  }
  if (method === "GET" && path === "/gifs/search") {
    return json(gifsFor(url.searchParams.get("q") ?? "").map((gif) => wireGif(gif, origin)));
  }
  if (method === "GET" && path === "/gifs/suggest") {
    const q = (url.searchParams.get("q") ?? "").toLowerCase();
    const limit = Number(url.searchParams.get("limit") ?? 20);
    const terms = [...new Set(gifCatalog.flatMap((gif) => gif.terms))];
    return json(terms.filter((term) => term !== q).slice(0, limit));
  }
  if (method === "POST" && path === "/gifs/select") {
    const body: any = await req.json().catch(() => ({}));
    gifSelects.push({ id: String(body.id), q: String(body.q ?? "") });
    return new Response(null, { status: 204 });
  }

  const befriend = (user: User, type: number) => {
    relationships.set(user.id, type);
    dispatch("RELATIONSHIP_ADD", {
      id: user.id, type, user: wireUser(user), nickname: null, since: new Date().toISOString(), should_notify: type === 3,
    });
  };
  // Sends Alice's request, or accepts theirs; Dave accepts hers a moment later.
  const request = (user: User) => {
    const before = relationships.get(user.id);
    if (before === 1 || before === 4) return;
    befriend(user, before === 3 ? 1 : 4);
    if (before !== 3 && user.id === users.dave.id) {
      setTimeout(() => relationships.get(user.id) === 4 && befriend(user, 1), FRIEND_ACCEPT_MS);
    }
  };
  // Applications' public objects, as the client asks for activities' icons.
  if (method === "GET" && path === "/applications/public") {
    return json(url.searchParams.getAll("application_ids").flatMap((id) => applications[id] ?? []));
  }
  if (method === "POST" && path === "/users/@me/relationships") {
    if (where() !== "Add Friend") return json({ message: "Invalid Form Body", code: 50035 }, 400);
    const body: any = await req.json().catch(() => ({}));
    const user = [...userById.values()].find((user) => user.username === body.username && user.id !== ALICE);
    if (!user) return json({ message: "Unknown User", code: 80004 }, 400);
    if (relationships.get(user.id) === 1) return json({ message: "You're already friends with that user.", code: 80007 }, 400);
    if (user.id === strangers.frank!.id) return json({ message: "Friend request failed", code: 80000 }, 400);
    request(user);
    return empty();
  }
  if ((m = path.match(/^\/users\/@me\/relationships\/(\d+)$/)) && (method === "PUT" || method === "DELETE")) {
    const id = m[1]!;
    const user = userById.get(id);
    if (!user || id === ALICE) return notFound("Unknown User", 10013);
    const location = where();
    if (!location) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    const before = relationships.get(id);
    if (method === "DELETE") {
      relationshipChanges.push({ method, user: id, type: null, location });
      if (before === undefined) return notFound("Unknown Relationship", 10011);
      relationships.delete(id);
      nicknames.delete(id);
      dispatch("RELATIONSHIP_REMOVE", { id, type: before, nickname: null });
      return empty();
    }
    const body: any = await req.json().catch(() => ({}));
    relationshipChanges.push({ method, user: id, type: typeof body.type === "number" ? body.type : null, location });
    if (body.type === 2) {
      nicknames.delete(id);
      befriend(user, 2);
      return empty();
    }
    // A stranger's request is accepted only with the confirmation the client
    // shows a warning for; without it Discord answers 80013.
    if (strangerRequests.has(id) && body.confirm_stranger_request !== true) {
      return json({ message: "You must confirm the friend request to add this user.", code: 80013 }, 400);
    }
    request(user);
    return empty();
  }
  if ((m = path.match(/^\/users\/@me\/relationships\/(\d+)\/ignore$/)) && (method === "PUT" || method === "DELETE")) {
    const id = m[1]!;
    if (!userById.get(id) || id === ALICE) return notFound("Unknown User", 10013);
    if (method === "PUT") ignored.add(id);
    else ignored.delete(id);
    dispatch("RELATIONSHIP_UPDATE", wireRelationship(id, relationships.get(id) ?? 0));
    return empty();
  }
  if (method === "PATCH" && (m = path.match(/^\/users\/@me\/relationships\/(\d+)$/))) {
    const id = m[1]!;
    if (relationships.get(id) !== 1) return json({ message: "Invalid Form Body", code: 50035 }, 400);
    const body: any = await req.json().catch(() => ({}));
    if (typeof body.nickname === "string" && body.nickname.length > 32) {
      return json({ message: "Invalid Form Body", code: 50035 }, 400);
    }
    if (body.nickname) nicknames.set(id, body.nickname);
    else nicknames.delete(id);
    dispatch("RELATIONSHIP_UPDATE", wireRelationship(id, 1));
    return empty();
  }

  // Alice's notes on people: Discord answers 404 for someone she has none on.
  if ((m = path.match(/^\/users\/@me\/notes\/(\d+)$/))) {
    const id = m[1]!;
    if (method === "GET") {
      setNoteReads(noteReads + (1));
      const note = notes.get(id);
      if (note === undefined) return notFound("Unknown User", 10013);
      return json({ note, note_user_id: id, user_id: ALICE });
    }
    if (method === "PUT") {
      const body: any = await req.json().catch(() => ({}));
      if (typeof body.note === "string" && body.note.length > 256) {
        return json({ message: "Invalid Form Body", code: 50035 }, 400);
      }
      if (body.note) notes.set(id, body.note);
      else notes.delete(id);
      dispatch("USER_NOTE_UPDATE", { id, note: body.note ?? "" });
      return empty();
    }
  }

  return null;
}
