// Edit this file. `bun run dev` builds it to plugin.js, which Icebreak runs, and
// Icebreak reloads the plugin whenever that changes.
icebreak.register({
    command({ options }) {
        return { notice: { text: `Hello, ${options.name || "world"}!` } };
    },
});
