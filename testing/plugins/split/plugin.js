// Split: marks a row, opens a Ctrl-clicked one beside the room on screen, and
// joins the call its Join button names.
icebreak.register({
    activate() {
        icebreak.call("ui.mark_row", {
            room: "discord:1:2",
            badges: [{ text: "SPLIT", tone: "accent" }],
            tooltip: "Ctrl-click opens it beside",
            buttons: [{ id: "join", icon: "play", label: "Join" }],
        });
    },
    input(input) {
        if (input.kind === "row_click") icebreak.call("ui.open_beside", { room: input.room });
        else if (input.slot === "channel.rows")
            icebreak.call("voice.join", { room: input.subject });
    },
});
