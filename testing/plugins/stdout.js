// A plugin that logs on every event. The helper's stdout is the pipe to
// Icebreak, so a line goes to the plugin's log and the next frame still reads.
icebreak.register({
    activate() {},
    event() {
        console.log("hello");
    },
});
