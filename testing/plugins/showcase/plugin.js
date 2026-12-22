// Showcase: a sound, a file the person saves, the call, the plugin's assets, and
// a card under each message.
const commands = {
    "showcase-play": () => icebreak.call("audio.play", { asset: "beep", volume: 60 }),
    "showcase-file": () =>
        icebreak.call("files.save", {
            name: "showcase.txt",
            text: "Saved by the Showcase plugin. It chose these words; you chose the folder.",
        }),
    "showcase-call": () => icebreak.call("voice.state"),
    "showcase-list": () => icebreak.call("assets.list"),
};

icebreak.register({
    activate() {},
    command({ name }) {
        const run = commands[name];
        return run && { value: run() };
    },
    decorate: () => ({
        annotation: {
            text: "a line under the message, from the plugin and never part of it",
            tone: "accent",
        },
        marks: [
            { text: "preview", style: "highlight" },
            { text: "game", style: "bold" },
        ],
        tree: {
            rows: [
                {
                    cells: [
                        { kind: "icon", src: "asset:logo.png", text: "logo" },
                        { kind: "text", text: "A card the plugin drew under this message." },
                    ],
                },
            ],
        },
    }),
});
