// A plugin that does ordinary work, for `tests/perf/waits.rs`: it cleans the
// links of a message being sent, keeps the last 20,000 messages and draws a
// panel of 100 of them.
const LIMIT = 20000;
const history = new Map(), order = [];
let at = 0;
const TRACKING = new Set(["utm_source", "utm_medium", "utm_campaign", "si", "igsh", "fbclid"]);
function clean(url) {
    const cut = url.indexOf("?");
    if (cut < 0) return url;
    const kept = url.slice(cut + 1).split("&").filter(pair => !TRACKING.has(pair.split("=")[0]));
    return url.slice(0, cut) + (kept.length ? "?" + kept.join("&") : "");
}
icebreak.register({
    activate() {},
    deactivate() {},
    event({ events }) {
        for (const event of events) {
            const id = event.payload.id + ":" + event.at;
            if (order[at]) history.delete(order[at]);
            order[at] = id;
            at = (at + 1) % LIMIT;
            history.set(id, {
                id,
                room: event.room,
                author: event.payload.author,
                body: event.payload.body,
                edits: [{ at: event.at, body: event.payload.body }],
            });
        }
    },
    hook({ subject: { draft } }) {
        if (!draft) return "unchanged";
        const body = draft.body.replace(/https?:\/\/\S+/g, clean);
        return body === draft.body ? "unchanged" : { changed: { draft: { ...draft, body } } };
    },
    command({ name }) {
        if (name === "spin") {
            for (const started = Date.now(); Date.now() - started < 15;);
            return "none";
        }
        const rows = [];
        for (let index = 0; index < 100; index++) {
            const message = history.get(order[(at - index - 1 + LIMIT) % LIMIT]);
            if (message)
                rows.push({
                    cells: [
                        { kind: "text", text: message.author.name },
                        { kind: "text", text: message.body.slice(0, 80) },
                        { kind: "button", text: "Copy", id: "copy:" + message.id },
                    ],
                });
        }
        icebreak.post("ui.set_slot", { slot: "panel", tree: { rows } });
        return "none";
    },
});
