// /socket-echo <port>: connects to a local port over `net.socket`, sends
// "hello\n", logs what comes back, and closes the connection.

/** The connection being made: its news arrives as this call's results. */
let waiting: number | undefined;

function heard(answer: HostReturn) {
    if (answer === "unsupported" || !("ok" in answer)) {
        console.error("the connection didn't open:", answer);
        waiting = undefined;
        return;
    }
    const { news, socket, data_base64, reason } = answer.ok;
    if (news === "connected") icebreak.call("net.send", { socket, text: "hello\n" });
    else if (news === "data") {
        console.log(`it answered: ${data_base64}`);
        icebreak.call("net.close", { socket });
    } else if (news === "closed") {
        console.log(`closed: ${reason}`);
        waiting = undefined;
    }
}

icebreak.register({
    command({ options: { port } }) {
        const answer = icebreak.call("net.connect", { host: "127.0.0.1", port });
        if (answer === "unsupported" || !("pending" in answer))
            return { notice: { text: `Not connecting: ${JSON.stringify(answer)}` } };
        waiting = Number(answer.pending.tag);
        return { notice: { text: `Connecting to port ${port}…` } };
    },
    event({ results }) {
        for (const { call, answer } of results) if (call === waiting) heard(answer);
    },
});
