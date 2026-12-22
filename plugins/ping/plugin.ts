// /ping: the smallest Icebreak plugin that does something. It answers with its
// `reply` setting, in the room the command was typed in. Its manifest also adds
// a row to a message's menu, which this ignores.
icebreak.register({
    command() {
        const reply = icebreak.call<string>("settings.get", { key: "reply" });
        const text = reply !== "unsupported" && "ok" in reply && reply.ok.trim() ? reply.ok : "pong";
        return { notice: { text } };
    },
});
