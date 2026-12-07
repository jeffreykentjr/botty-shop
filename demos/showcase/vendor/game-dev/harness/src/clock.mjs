// The engine clock. In "fixed" mode time moves only inside advance(): the page's
// performance.now, Date, requestAnimationFrame and timers all read this clock, so
// two runs with the same seed and inputs draw the same frames. In "real" mode
// start() runs the fixed-step accumulator loop against the display.

export const STEP_MS = 1000 / 60;
export const MAX_FRAME_MS = 250;           // frame-time clamp (spiral-of-death guard)
export const FIXED_EPOCH_MS = 946684800000; // Date.now() at engine time 0 in fixed mode: 2000-01-01T00:00:00Z

/**
 * @param {object} options
 * @param {"real"|"fixed"} options.mode
 * @param {number} [options.stepMs]
 * @param {(dtMs: number) => void} [options.step]    one fixed simulation step
 * @param {(alpha: number) => void} [options.render] draw one frame
 * @param {() => void} [options.afterAdvance]        runs after every advance()
 * @param {() => void} [options.afterFrame]          runs after each frame the clock runs (render counters close their frame)
 * @param {object} [options.target]                  the global to patch (default globalThis)
 * @param {object} [options.patch]                   { performance, date, raf, timers } booleans, all true by default
 * @param {boolean} [options.loading]                fixed mode: timers stay on the wall clock until loaded() is called,
 *                                                   so a loader that polls with setTimeout (shader compiles, decoders) finishes
 */
export function createClock(options = {}) {
  const mode = options.mode === "fixed" ? "fixed" : "real";
  const stepMs = options.stepMs ?? STEP_MS;
  if (!(stepMs > 0)) throw new RangeError("stepMs must be positive");
  const target = options.target ?? globalThis;
  const patch = { performance: true, date: true, raf: true, timers: true, ...options.patch };
  const hooks = { step: options.step, render: options.render, afterAdvance: options.afterAdvance, afterFrame: options.afterFrame };

  const real = {
    now: target.performance?.now ? target.performance.now.bind(target.performance) : () => Date.now(),
    Date: target.Date,
    requestAnimationFrame: target.requestAnimationFrame?.bind(target),
    cancelAnimationFrame: target.cancelAnimationFrame?.bind(target),
    setTimeout: target.setTimeout?.bind(target),
    clearTimeout: target.clearTimeout?.bind(target),
    setInterval: target.setInterval?.bind(target),
    clearInterval: target.clearInterval?.bind(target),
  };

  let tick = 0;             // fixed steps taken
  let frames = 0;           // frames rendered by advance()
  let nextId = 1;
  let rafQueue = [];        // [{ id, callback }]
  const timers = new Map(); // id -> { due, callback, args, every }
  let stopped = false;
  let installed = false;
  let loading = options.loading === true;
  let restore = () => {};
  let loopHandle = null;
  let realOrigin = null;

  const fixedNow = () => tick * stepMs;
  const now = mode === "fixed" ? fixedNow : () => {
    if (realOrigin === null) realOrigin = real.now();
    return real.now() - realOrigin;
  };

  function runTimers() {
    // Fire every timer due at or before now, earliest first, ties by creation order.
    for (;;) {
      let pick = null;
      for (const [id, timer] of timers) {
        if (timer.due <= fixedNow() + 1e-9 && (!pick || timer.due < pick.timer.due)) pick = { id, timer };
      }
      if (!pick) return;
      const { id, timer } = pick;
      if (timer.every === null) timers.delete(id);
      else timer.due += Math.max(timer.every, stepMs);
      timer.callback(...timer.args);
    }
  }

  function runFrame() {
    const queue = rafQueue;
    rafQueue = [];
    for (const entry of queue) entry.callback(fixedNow());
    frames += 1;
    if (hooks.afterFrame) hooks.afterFrame();
  }

  function install() {
    if (mode !== "fixed" || installed) return;
    installed = true;
    const undo = [];
    const set = (object, key, value) => {
      const had = Object.prototype.hasOwnProperty.call(object, key);
      const before = object[key];
      try { object[key] = value; } catch { Object.defineProperty(object, key, { value, configurable: true, writable: true }); }
      undo.push(() => { if (had) object[key] = before; else delete object[key]; });
    };
    if (patch.performance && target.performance) set(target.performance, "now", fixedNow);
    if (patch.date && real.Date) {
      const RealDate = real.Date;
      class EngineDate extends RealDate {
        constructor(...args) { if (args.length) super(...args); else super(FIXED_EPOCH_MS + fixedNow()); }
        static now() { return FIXED_EPOCH_MS + fixedNow(); }
      }
      set(target, "Date", EngineDate);
    }
    if (patch.raf) {
      set(target, "requestAnimationFrame", (callback) => {
        const id = nextId++;
        rafQueue.push({ id, callback });
        return id;
      });
      set(target, "cancelAnimationFrame", (id) => { rafQueue = rafQueue.filter((entry) => entry.id !== id); });
    }
    if (patch.timers) {
      const add = (every) => (callback, delay = 0, ...args) => {
        if (loading) return (every ? real.setInterval : real.setTimeout)(callback, delay, ...args);
        const id = nextId++;
        const wait = Math.max(0, Number(delay) || 0);
        timers.set(id, { due: fixedNow() + wait, callback, args, every: every ? wait : null });
        return id;
      };
      // Engine ids start at 1 and so can a real id from the loading phase: clear both.
      const clear = (id) => { if (!timers.delete(id)) { real.clearTimeout(id); real.clearInterval(id); } };
      set(target, "setTimeout", add(false));
      set(target, "setInterval", add(true));
      set(target, "clearTimeout", clear);
      set(target, "clearInterval", clear);
    }
    restore = () => { for (const fn of undo.reverse()) fn(); installed = false; };
  }

  function advance(ms) {
    if (mode !== "fixed") throw new RangeError("clock.advance needs the fixed clock (?clock=fixed)");
    if (!(ms >= 0) || !Number.isFinite(ms)) throw new RangeError("advance(ms) needs a finite, non-negative number");
    if (stopped) return 0;
    const steps = Math.ceil(ms / stepMs - 1e-9);
    for (let i = 0; i < steps && !stopped; i += 1) {
      tick += 1;
      runTimers();
      if (hooks.step) hooks.step(stepMs);
      else runFrame(); // a game with only a requestAnimationFrame loop sees one frame per step
    }
    if (hooks.step) runFrame();
    if (hooks.render) { hooks.render(1); if (hooks.afterFrame) hooks.afterFrame(); }
    if (hooks.afterAdvance) hooks.afterAdvance();
    return steps;
  }

  /** Real mode: fixed update, variable render, frame time clamped at MAX_FRAME_MS. Fixed mode: no-op. */
  function start() {
    if (mode === "fixed" || loopHandle !== null || !real.requestAnimationFrame) return;
    let last = now();
    let lag = 0;
    const frame = () => {
      const current = now();
      lag += Math.min(Math.max(current - last, 0), MAX_FRAME_MS);
      last = current;
      while (lag >= stepMs && !stopped) {
        tick += 1;
        if (hooks.step) hooks.step(stepMs);
        lag -= stepMs;
      }
      if (hooks.render) hooks.render(lag / stepMs);
      frames += 1;
      if (hooks.afterFrame) hooks.afterFrame();
      if (hooks.afterAdvance) hooks.afterAdvance();
      loopHandle = stopped ? null : real.requestAnimationFrame(frame);
    };
    loopHandle = real.requestAnimationFrame(frame);
  }

  function stop() {
    stopped = true;
    if (loopHandle !== null && real.cancelAnimationFrame) real.cancelAnimationFrame(loopHandle);
    loopHandle = null;
  }

  /** Back to engine time 0 with no pending timers or frames (used by trace.replay). */
  function reset() {
    tick = 0;
    frames = 0;
    stopped = false;
    rafQueue = [];
    timers.clear();
    realOrigin = null;
  }

  install();
  return {
    mode, stepMs, now, advance, start, stop, reset, real,
    get tick() { return tick; },
    get frames() { return frames; },
    get stopped() { return stopped; },
    resume() { stopped = false; },
    /** Fixed mode: loading is over; timers set from now on run on engine time. */
    loaded() { loading = false; },
    get loading() { return loading; },
    uninstall() { restore(); },
  };
}
