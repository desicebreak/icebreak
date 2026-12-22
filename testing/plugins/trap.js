// A plugin that throws in `activate`: FaultKind::Trap, its instance gone, and
// the others still served.
icebreak.register({
    activate() {
        throw new Error("unreachable");
    },
});
