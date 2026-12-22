// A hook that reads one of its settings and answers with it as the draft's
// body. An answer of `pending` has no `ok`, and what it answers then isn't a
// HookOutcome.
icebreak.register({
    activate() {},
    event() {},
    hook() {
        const { ok } = icebreak.call("settings.get", { key: "signature" });
        if (ok === undefined) return "pending";
        return { changed: { draft: { room: "room-1", body: ok, attachments: [] } } };
    },
});
