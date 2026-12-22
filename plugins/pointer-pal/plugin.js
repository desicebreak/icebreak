(() => {
  // plugins/pointer-pal/plugin.ts
  var CELL = 32;
  var SHOWN = 48;
  var STEP = 7;
  var NEAR = 28;
  var AWAKE_FPS = 12;
  var ASLEEP_FPS = 2;
  var SLEEP_AFTER_MS = 1e4;
  var cat = { x: -SHOWN, y: -SHOWN, placed: false, frame: 0, stillSince: 0, asleep: false, jump: 0 };
  var pointer;
  function draw() {
    const cell = cat.jump > 0 ? 4 : cat.asleep ? 3 : cat.frame;
    const answer = icebreak.call("overlay.set", {
      sprites: [
        {
          id: "cat",
          image: "cat",
          x: cat.x,
          y: cat.y,
          width: SHOWN,
          height: SHOWN,
          crop: [cell * CELL, 0, CELL, CELL],
          clickable: true
        }
      ],
      fps: cat.asleep ? ASLEEP_FPS : AWAKE_FPS
    });
    if (answer !== "unsupported" && "error" in answer)
      console.error(`the cat couldn't be drawn: ${answer.error.message}`);
  }
  function step(now, at, width, height) {
    if (!cat.placed)
      Object.assign(cat, { x: width / 2, y: height / 2, placed: true, stillSince: now });
    if (at?.[0] !== pointer?.[0] || at?.[1] !== pointer?.[1]) {
      pointer = at;
      cat.stillSince = now;
      cat.asleep = false;
    }
    if (cat.jump > 0)
      cat.jump -= 1;
    if (!at) {
      cat.frame = 0;
      return;
    }
    const dx = at[0] - SHOWN / 2 - cat.x;
    const dy = at[1] + 8 - cat.y;
    const distance = Math.hypot(dx, dy);
    if (distance > NEAR) {
      cat.x += dx / distance * STEP;
      cat.y += dy / distance * STEP;
      cat.frame = cat.frame === 1 ? 2 : 1;
    } else {
      cat.frame = 0;
      if (now - cat.stillSince > SLEEP_AFTER_MS)
        cat.asleep = true;
    }
  }
  icebreak.register({
    activate: draw,
    input(input) {
      if (input.kind === "overlay_frame")
        step(input.at_ms, input.pointer, input.width, input.height);
      else if (input.kind === "overlay_click")
        Object.assign(cat, { jump: 4, asleep: false });
      else
        return;
      draw();
    }
  });
})();
