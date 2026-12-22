// A plugin whose input handler starts a share, for the path where Icebreak's
// answer is late: the call waits on the parent, and a short loop of the
// plugin's own follows. The test checks it is never faulted for that lateness.
icebreak.register({
    activate() {},
    event() {},
    input() {
        icebreak.call("voice.go_live", { resolution: "1080", fps: 120 });
        let sum = 0;
        for (let i = 0; i < 200000; i++) sum += i;
    },
});
