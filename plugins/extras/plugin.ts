// Extras: opens Spotify and Steam links in their apps, keeps DMs first in the
// quick switcher, puts startup timing in the window title, toasts relationship
// changes, and replaces `timeline.intro` with a welcome of its own.
const SPOTIFY = new Set(["track", "album", "playlist", "artist", "episode", "show"]);
const DICE =
    "https://upload.wikimedia.org/wikipedia/commons/thumb/4/47/PNG_transparency_demonstration_1.png/330px-PNG_transparency_demonstration_1.png";

/** The app a link opens in, if it is one this knows. */
function offerFor(url: string) {
    const [path = ""] = url.split(/[?#]/, 1);
    const [, , kind = "", id = ""] =
        /^https:\/\/open\.spotify\.com\/(intl-[^/]*\/)?([^/]+)\/([A-Za-z0-9]+)(?:\/|$)/.exec(path) ?? [];
    if (SPOTIFY.has(kind)) return { label: "Open in Spotify", uri: `spotify:${kind}:${id}` };
    const steam = /^https:\/\/store\.steampowered\.com\/app\/(\d+)/.exec(path);
    if (steam) return { label: "Open in Steam", uri: `steam://store/${steam[1]}` };
}

const toast = (text: string) => icebreak.post("ui.toast", { text });

function welcome(name: string | undefined) {
    const row = (cell: object) => ({ cells: [cell] });
    icebreak.post("ui.set_slot", {
        slot: "timeline.intro",
        tree: {
            rows: [
                row({ kind: "heading", text: name ? `Welcome to #${name}` : "Welcome" }),
                row({ kind: "image", src: DICE, text: "Dice, from Wikimedia Commons" }),
                row({ kind: "text", text: "This welcome is the Extras plugin's, in place of Icebreak's." }),
            ],
        },
    });
}

icebreak.register({
    hook({ subject: { link, switcher } }) {
        if (link) {
            const offer = offerFor(link.url);
            return offer && { changed: { link: { url: link.url, offer } } };
        }
        if (switcher) {
            const dms = switcher.places.filter(place => place.kind === "dm");
            const others = switcher.places.filter(place => place.kind !== "dm");
            return { changed: { switcher: { query: switcher.query, places: [...dms, ...others] } } };
        }
    },
    event({ events }) {
        for (const { kind, payload } of events) {
            const person = payload.person ?? "someone";
            if (kind === "startup_timing" && typeof payload.ready_ms === "number")
                icebreak.post("window.set_title", { suffix: `ready in ${(payload.ready_ms / 1000).toFixed(1)} s` });
            else if (kind === "relationship_add") toast(`${person} is your friend now`);
            else if (kind === "relationship_remove" && payload.was === "friend")
                toast(`${person} is no longer your friend`);
            else if (kind === "relationship_request" && payload.incoming) toast(`${person} sent you a friend request`);
            else if (kind === "room_selected") welcome(payload.name);
        }
    },
});
