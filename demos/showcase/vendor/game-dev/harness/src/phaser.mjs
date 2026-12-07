// Phaser 4 glue for the harness. It imports no engine: pass it the Phaser.Game.
//
//   const harness = installHarness(adapter);              // before new Phaser.Game, so the clock owns its loop
//   const phaserGame = new Phaser.Game({ ..., fps: { smoothStep: false } });
//   adapter.sceneReport = () => phaserSceneReport(phaserGame);
//   Object.assign(adapter, renderOnDemand(phaserGame, { busy: () => walking }));
//
// phaserSceneReport lists every visible game object that has a name as an entity, placed in page
// pixels through its camera (rotation ignored). Draw calls, triangles and programs are filled by
// installHarness from the WebGL counters. renderOnDemand sleeps Phaser's loop whenever nothing
// is changing and wakes it for one step when the harness says something did.

const visibleIn = (object) => {
  for (let node = object; node; node = node.parentContainer) if (node.visible === false || node.alpha === 0) return false;
  return true;
};

function* walk(list, depth = 0) {
  for (const object of list ?? []) {
    yield object;
    if (Array.isArray(object.list) && depth < 16) yield* walk(object.list, depth + 1);
  }
}

/** The camera-to-page transform for one point in world space. */
function toPage(camera, canvasRect, sx, sy, scroll) {
  const zoom = camera.zoom ?? 1;
  const ox = camera.width * (camera.originX ?? 0.5), oy = camera.height * (camera.originY ?? 0.5);
  const x = camera.x + ox + zoom * (sx - scroll[0] * camera.scrollX - ox);
  const y = camera.y + oy + zoom * (sy - scroll[1] * camera.scrollY - oy);
  return [canvasRect.x + x * canvasRect.sx, canvasRect.y + y * canvasRect.sy];
}

/**
 * A scene report from a running Phaser game: viewport, canvas_rect and entities.
 * entity rows: { id, category, screen_rect, depth, scene, ...getData("entity") }.
 */
export function phaserSceneReport(phaserGame, { scenes } = {}) {
  const canvas = phaserGame.canvas;
  const box = canvas?.getBoundingClientRect?.() ?? { x: 0, y: 0, width: canvas?.width ?? 0, height: canvas?.height ?? 0 };
  const rect = { x: box.x, y: box.y, sx: canvas?.width ? box.width / canvas.width : 1, sy: canvas?.height ? box.height / canvas.height : 1 };
  const round = (n) => Math.round(n * 100) / 100;
  const entities = [];
  const active = scenes ?? phaserGame.scene.getScenes(true);
  for (const scene of active) {
    const camera = scene.cameras?.main;
    if (!camera) continue;
    for (const object of walk(scene.children?.list)) {
      if (!object.name || typeof object.getBounds !== "function" || !visibleIn(object)) continue;
      let top = object;
      while (top.parentContainer) top = top.parentContainer;
      const scroll = [top.scrollFactorX ?? 1, top.scrollFactorY ?? 1];
      const b = object.getBounds();
      const [x0, y0] = toPage(camera, rect, b.x, b.y, scroll);
      const [x1, y1] = toPage(camera, rect, b.x + b.width, b.y + b.height, scroll);
      const extra = typeof object.getData === "function" ? object.getData("entity") ?? {} : {};
      entities.push({ id: object.name, category: extra.category ?? object.type?.toLowerCase?.() ?? "object",
        screen_rect: [round(x0), round(y0), round(x1 - x0), round(y1 - y0)], depth: object.depth ?? 0,
        scene: scene.sys?.settings?.key ?? null, ...extra });
    }
  }
  return {
    viewport: [globalThis.innerWidth ?? Math.round(box.width), globalThis.innerHeight ?? Math.round(box.height)],
    canvas_rect: [round(box.x), round(box.y), round(box.width), round(box.height)],
    entities,
  };
}

/**
 * Render on demand. Returns { idle, wake } for the harness adapter. After each rendered frame the
 * loop sleeps if nothing is dirty, no tween runs in an active scene and busy() is false; wake()
 * (the harness calls it after every act and on invalidate) resets Phaser's delta so the sleep
 * is not replayed as one long frame, then steps once at once.
 */
export function renderOnDemand(phaserGame, { busy = () => false, enabled = true } = {}) {
  const loop = phaserGame.loop;
  let dirty = true;
  let wakes = 0, sleeps = 0;
  const tweening = () => phaserGame.scene.getScenes(true).some((scene) => (scene.tweens?.getTweens?.().length ?? 0) > 0);
  const idle = () => !dirty && !busy() && !tweening();
  if (enabled) {
    phaserGame.events.on("postrender", () => {
      dirty = false;
      if (idle() && loop.running) { loop.sleep(); sleeps += 1; }
    });
  }
  return {
    idle: () => (enabled ? idle() && !loop.running : false),
    wake() {
      dirty = true;
      if (!enabled || loop.running) return;
      wakes += 1;
      loop.resetDelta();
      loop.wake();
    },
    get stats() { return { wakes, sleeps, running: loop.running }; },
  };
}

/**
 * Resolves after Phaser has booted and drawn its first frame. Phaser boots on the wall clock
 * (its default textures decode asynchronously); under the fixed clock its loop then waits on
 * the harness, so this advances one step at a time until the first frame is drawn. The number
 * of steps does not depend on the machine, so engine time at ready is the same on every run.
 * Pass the result as the adapter's ready.
 */
export function bootPhaser(phaserGame, harness, { maxSteps = 120 } = {}) {
  return new Promise((resolve, reject) => {
    let drawn = false;
    phaserGame.events.once("postrender", () => { drawn = true; if (harness.clock.mode !== "fixed") resolve(); });
    const started = () => {
      if (harness.clock.mode !== "fixed") return;
      for (let i = 0; i < maxSteps && !drawn; i += 1) harness.clock.advance(harness.clock.stepMs);
      if (drawn) resolve(); else reject(new Error(`Phaser drew no frame in ${maxSteps} fixed steps`));
    };
    // READY fires just before Game.start() starts the loop: step once that has run.
    if (phaserGame.isRunning) started(); else phaserGame.events.once("ready", () => queueMicrotask(started));
  });
}
