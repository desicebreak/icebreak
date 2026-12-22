// A plugin whose event handler asks for an `http.fetch`, which the parent's
// network gate answers with a later event.
icebreak.register({
    activate() {},
    event() {
        icebreak.call("http.fetch", { method: "GET", url: "https://api.example.com/version" });
    },
});
