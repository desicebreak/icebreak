// Runs before a plugin's script, in its own VM. Defines `icebreak` and
// `console`, and answers the function the host calls the plugin's handlers
// through.
(hostCall, hostPost, encodeUtf8, decodeUtf8) => {
    "use strict";
    // Taken now: a script that changes the builtins changes only its own.
    const { parse, stringify } = JSON;
    const { keys, freeze, defineProperty } = Object;
    let plugin;
    const request = (method, payload) => stringify({ method, payload: payload ?? {} });
    const post = (method, payload) => hostPost(request(method, payload));
    const icebreak = freeze({
        register(definition) {
            if (plugin) throw new Error("a plugin registers once");
            if (typeof definition !== "object" || definition === null)
                throw new Error("icebreak.register takes an object of handlers");
            plugin = definition;
        },
        call: (method, payload) => parse(hostCall(request(method, payload))),
        post,
        encodeUtf8,
        decodeUtf8: (bytes, lossy) => decodeUtf8(bytes, lossy === true) ?? undefined,
    });
    const shown = value => {
        if (typeof value === "string") return value;
        if (value instanceof Error) return `${value}\n${value.stack}`;
        try {
            return stringify(value) ?? String(value);
        } catch {
            return String(value);
        }
    };
    const line = level => (...values) =>
        post("log", { level, target: "console", message: values.map(shown).join(" ") });
    const console = freeze({
        debug: line("debug"),
        log: line("info"),
        info: line("info"),
        warn: line("warn"),
        error: line("error"),
    });
    defineProperty(globalThis, "icebreak", { value: icebreak });
    defineProperty(globalThis, "console", { value: console });
    // `ib_x` is the handler `x`; any other name is one of its `exports`, which
    // other plugins call. An empty name asks which of both there are.
    return (name, text) => {
        if (!plugin) throw new Error("the script never called icebreak.register");
        const { exports = {} } = plugin;
        if (name === "") {
            const handlers = keys(plugin).filter(key => typeof plugin[key] === "function");
            return stringify([...handlers.map(key => "ib_" + key), ...keys(exports)]);
        }
        const handler = name.startsWith("ib_");
        const answer = handler
            ? plugin[name.slice(3)](text ? parse(text) : undefined)
            : exports[name](text);
        if (answer instanceof Promise)
            throw new Error("it answered a promise: a handler answers at once, and icebreak.call waits");
        if (answer === undefined || answer === null) return null;
        return handler || typeof answer !== "string" ? stringify(answer) : answer;
    };
}
