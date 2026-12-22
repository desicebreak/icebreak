(() => {
  // plugins/ping/plugin.ts
  icebreak.register({
    command() {
      const reply = icebreak.call("settings.get", { key: "reply" });
      const text = reply !== "unsupported" && "ok" in reply && reply.ok.trim() ? reply.ok : "pong";
      return { notice: { text } };
    }
  });
})();
