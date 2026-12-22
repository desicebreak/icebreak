// The well-behaved plugin the other scenarios start from: it activates, takes
// its events, and answers a hook "unchanged" so a chain may include it.
icebreak.register({
    activate() {},
    deactivate() {},
    event() {},
    hook: () => "unchanged",
    command() {},
    decorate() {},
});
