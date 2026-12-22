// A plugin that activates and then spins in its hook. The watchdog cancels it at
// the hook's deadline and the chain goes on without it.
icebreak.register({
    activate() {},
    event() {},
    hook() {
        for (;;) {}
    },
});
