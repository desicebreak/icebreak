// A plugin that eats its own memory: `activate` allocates until the VM's limit
// refuses, which is FaultKind::OutOfMemory and the end of the instance.
icebreak.register({
    activate() {
        const chunks = [];
        for (;;) chunks.push(new Uint8Array(65536));
    },
});
