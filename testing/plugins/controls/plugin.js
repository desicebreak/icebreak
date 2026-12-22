// Controls: buttons in the voice panel, keybinds, a composer attachment, a sound
// of its own, an activity, and Spotify.
let playing = true;

const button = (id, icon, text, tooltip) => ({ kind: "button", id, icon, text, tooltip });
const slot = (slot, cells) => icebreak.call("ui.set_slot", { slot, tree: { rows: [{ cells }] } });

function drawPanel() {
    slot("voice.panel", [
        button("back", "previous", "Back", "Previous song"),
        playing ? button("toggle", "pause", "Pause", "Pause") : button("toggle", "play", "Play", "Play"),
        button("next", "next", "Next", "Next song"),
    ]);
}

const commands = {
    "controls-activity": () =>
        icebreak.call("activity.set", {
            kind: "listening",
            name: "Controls sample",
            details: "Skipping songs from Icebreak",
            buttons: [{ label: "Icebreak", url: "https://github.com/desicebreak/icebreak" }],
        }),
    "controls-clear": () => icebreak.call("activity.clear"),
    "controls-now": () => icebreak.call("spotify.now"),
};

icebreak.register({
    activate() {
        drawPanel();
        slot("composer", [{ kind: "button", id: "share", text: "Share logo" }]);
    },
    event({ events, results }) {
        const told = [...events.map(event => event.payload), ...results.map(({ answer }) => answer?.ok)]
            .map(news => news?.playing)
            .findLast(news => typeof news === "boolean");
        if (told === undefined) return;
        playing = told;
        drawPanel();
    },
    input(input) {
        const action = input.id ?? input.action;
        if (action === "back") icebreak.call("spotify.previous");
        else if (action === "next") icebreak.call("spotify.next");
        else if (action === "toggle") {
            icebreak.call(playing ? "spotify.pause" : "spotify.play");
            playing = !playing;
            drawPanel();
        } else if (action === "share" && typeof input.subject === "string")
            icebreak.call("messages.attach", {
                room: input.subject,
                body: "Sent with the Controls sample",
                attachments: [{ name: "logo.png", asset: "logo" }],
            });
    },
    command({ name }) {
        const run = commands[name];
        return run && { value: run() };
    },
});
