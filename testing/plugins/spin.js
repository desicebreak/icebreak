// A plugin that never leaves `activate`. The watchdog cancels its VM, and the
// helper keeps running the others.
icebreak.register({
    activate() {
        for (;;) {}
    },
});
