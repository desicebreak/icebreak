// Controls for Alice's account and presence.
import { ALICE, nitro, setNitro } from "../base/config.ts";
import { users } from "../base/users.ts";
import {
  alicePresence,
  mergeSettings,
  rejectSettings,
  setRejectSettings,
  setSettings,
  settings,
  settingsReads,
  settingsWrites,
} from "../base/settings.ts";
import { wireUser } from "../base/looks.ts";
import { notFound } from "../base/http.ts";
import { aliceProfile, memberNicks, serverProfile } from "../chat/members.ts";
import { churn, setChurn } from "../chat/history_inputs.ts";
import { dispatch, sockets } from "../gateway/gateway.ts";
import { presences } from "../guild/presence.ts";
import { lookPresence } from "../guild/member_looks.ts";
import { uploads } from "../app/invites_events.ts";
import { changeMembers } from "../guild/member_list.ts";
import { listed } from "../seed/member_list.ts";

export async function accountControls(req: Request, path: string, origin: string, url: URL): Promise<Response | null> {
  if (req.method === "POST" && path === "/_control/nitro") {
    setNitro(!url.searchParams.has("off"));
    dispatch("USER_UPDATE", { ...wireUser(users.alice), premium_type: nitro ? 2 : 0 });
    return new Response(nitro ? "Alice has Nitro\n" : "Alice has no Nitro\n");
  }
  if (path === "/_control/profile") {
    const { global_name, avatar } = users.alice;
    return Response.json({ global_name, avatar, ...aliceProfile });
  }
  if (req.method === "POST" && path === "/_control/profile-reset") {
    Object.assign(users.alice, { global_name: "Alice", avatar: "alice1", clan: null });
    Object.assign(aliceProfile, { bio: "", pronouns: "", banner: null, accent_color: null });
    dispatch("USER_UPDATE", { ...wireUser(users.alice), premium_type: nitro ? 2 : 0 });
    return new Response("Alice's profile is as it started\n");
  }
  if (path === "/_control/server-profile") {
    return Response.json({ nick: memberNicks.get(ALICE) ?? null, ...serverProfile(ALICE) });
  }
  if (req.method === "PUT" && path.startsWith("/_upload/")) {
    const upload = uploads.get(decodeURIComponent(path.slice("/_upload/".length)));
    if (!upload) return notFound();
    upload.data = new Uint8Array(await req.arrayBuffer());
    return new Response(null, { status: 200 });
  }
  if (path === "/_control/health") return new Response("ok\n");
  if (path === "/_control/presence") return Response.json(alicePresence);
  if (req.method === "POST" && path === "/_control/other-session") {
    // Alice's phone comes online playing a song, as SESSIONS_REPLACE
    // lists every session of hers with what each shows.
    const own = [...sockets].filter(ws => ws.data.identified).map(ws => ({
      session_id: ws.data.session, status: "online", activities: [], active: true,
      client_info: { client: "web", os: "linux", version: 0 },
    }));
    const song = {
      type: 2, name: "Spotify", id: "spotify:1", application_id: null, created_at: Date.now(),
      details: "Song on the phone", state: "An artist", sync_id: "4uLU6hMCjMI75M1A2tKUQC",
      timestamps: { start: Date.now() - 30_000, end: Date.now() + 150_000 },
      assets: { large_image: "spotify:ab67616d0000b273", large_text: "An album" },
    };
    // With more than one session, Discord puts a merged one, "all", first.
    dispatch("SESSIONS_REPLACE", [{
      session_id: "all", status: "online", active: true,
      client_info: { client: "unknown", os: "unknown", version: 0 },
      activities: [song],
    }, ...own, {
      session_id: "fake-phone", status: "online", active: true,
      client_info: { client: "mobile", os: "ios", version: 0 },
      activities: [song],
    }]);
    return new Response("online\n");
  }
  if (path === "/_control/settings") {
    if (req.method === "POST") {
      const body: any = await req.json();
      if (body.reject_next === true) setRejectSettings(true);
      if (typeof body.settings === "string") {
        setSettings(mergeSettings(settings, body.settings));
        dispatch("USER_SETTINGS_PROTO_UPDATE", { settings: { type: 1, proto: body.settings }, partial: true });
      }
    }
    return Response.json({ settings, reads: settingsReads, writes: settingsWrites });
  }
  if (req.method === "POST" && path === "/_control/bob-away") {
    // Bob goes idle with a custom status, as his friends hear it.
    presences[users.bob.id] = {
      status: "idle",
      activities: [{ type: 4, name: "Custom Status", state: "brb, making tea", emoji: { name: "🍵" } }],
    };
    dispatch("PRESENCE_UPDATE", { user: { id: users.bob.id }, client_status: {}, ...presences[users.bob.id] });
    return new Response("Bob is away\n");
  }
  if (req.method === "POST" && path === "/_control/bob-mobile") {
    presences[users.bob.id] = { status: "online", activities: [], client_status: { mobile: "online" } };
    dispatch("PRESENCE_UPDATE", { user: { id: users.bob.id }, ...presences[users.bob.id] });
    return new Response("Bob is on his phone\n");
  }
  if (req.method === "POST" && path === "/_control/churn-start") {
    let turn = 0;
    clearInterval(churn);
    setChurn(setInterval(() => {
      const person = listed[(turn++ * 7) % listed.length]!;
      changeMembers(() => {
        presences[person.id] = presences[person.id]!.status === "offline"
          ? lookPresence(listed.indexOf(person))
          : { status: "offline", activities: [] };
        dispatch("PRESENCE_UPDATE", { user: { id: person.id }, client_status: {}, ...presences[person.id] });
      });
    }, 100));
    return new Response("churn\n");
  }
  if (req.method === "POST" && path === "/_control/churn-stop") {
    clearInterval(churn);
    return new Response("no churn\n");
  }
  if (req.method === "POST" && path === "/_control/bob-offline") {
    presences[users.bob.id] = { status: "offline", activities: [] };
    dispatch("PRESENCE_UPDATE", { user: { id: users.bob.id }, client_status: {}, ...presences[users.bob.id] });
    return new Response("Bob is offline\n");
  }

  return null;
}
