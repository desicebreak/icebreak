// A plugin that refuses to start by answering false from `activate`. The test
// expects FaultKind::ActivateFailed and a helper that is still running.
icebreak.register({
    activate: () => false,
    event() {},
});
