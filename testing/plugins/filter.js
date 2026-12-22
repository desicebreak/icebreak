// A filter: the plugin an outgoing message stops at, and the one a chain
// rewrites the text in. It answers a draft of its own, which the chain carries
// forward and the send then goes out with.
icebreak.register({
    activate() {},
    deactivate() {},
    event() {},
    hook: () => ({ changed: { draft: { room: "filtered-room", body: "filtered", attachments: [] } } }),
    command() {},
    decorate() {},
});
