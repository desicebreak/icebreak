(() => {
  // plugin-kit/plugin.ts
  icebreak.register({
    command({ options }) {
      return { notice: { text: `Hello, ${options.name || "world"}!` } };
    }
  });
})();
