// installHarness(game, options) puts the window.__game state API on the page:
// seed, engine clock, named RNG streams, state(), legalActions(), act(), invariants,
// trace, sceneReport(), ready, and the render-on-demand signal (idle, settled, invalidate,
// renderStats). It assumes no engine: three.js, Phaser and plain canvas pages all work.
// See ../../CONTRACTS.md section (b).

import { createClock, STEP_MS, MAX_FRAME_MS } from "./clock.mjs";
import { createStreams, toUint32 } from "./rng.mjs";
import { collectAx, collectUi } from "./ui.mjs";
import { isLegalAction } from "./legal.mjs";
import { instrumentWebGL } from "./gl.mjs";

export { createClock, STEP_MS, MAX_FRAME_MS } from "./clock.mjs";
export { createStreams, mulberry32, streamSeed } from "./rng.mjs";
export { collectAx, collectUi, parseColor } from "./ui.mjs";
export { RANGE, choiceCount, isContinuous, isLegalAction, matchesLegal, sampleLegal } from "./legal.mjs";
export { instrumentWebGL } from "./gl.mjs";

export const TRACE_VERSION = 1;
export const SCENE_REPORT_VERSION = 1;

const isThenable = (value) => Boolean(value && typeof value.then === "function");
const ms = (n) => Math.round(n * 1000) / 1000;

/** Invariants most games want. Pass the same adapter you give installHarness. */
export const invariant = {
  /** No state with zero legal actions before the end. over() says the run has ended. */
  noDeadEnd: (game, over) => ({
    id: "no-dead-end",
    check: () => (game.legalActions().length > 0 || over() ? true : "no legal action and the run is not over"),
  }),
  /** state() survives JSON and holds only finite numbers. */
  finiteState: (game) => ({
    id: "finite-state",
    check: () => {
      const bad = [];
      const walk = (value, path) => {
        if (typeof value === "number" && !Number.isFinite(value)) bad.push(path);
        else if (value && typeof value === "object") for (const [k, v] of Object.entries(value)) walk(v, path ? `${path}.${k}` : k);
      };
      walk(game.state(), "");
      return bad.length ? `non-finite number at ${bad.join(", ")}` : true;
    },
  }),
  /** A named number never goes below zero. */
  nonNegative: (game, field) => ({
    id: `${field}-non-negative`,
    check: () => { const v = game.state()[field]; return v >= 0 ? true : `${field}=${v}`; },
  }),
};

/**
 * @param {object} game     the adapter: state, legalActions, act, and optionally isLegal, step, render, reset,
 *                          invariants, sceneReport, guidance, tension, idle, wake, ready, renderer, build, level
 * @param {object} [options] seed, clock, stepMs, textScale, seedMathRandom, patch, target, search, expose,
 *                          onViolation, allowRandom, allowLibraries, countDraws
 */
export function installHarness(game, options = {}) {
  for (const name of ["state", "legalActions", "act"]) {
    if (typeof game?.[name] !== "function") throw new TypeError(`installHarness: game.${name} must be a function`);
  }
  const target = options.target ?? globalThis;
  const params = new URLSearchParams(options.search ?? target.location?.search ?? "");
  let seed = toUint32(options.seed ?? params.get("seed") ?? 1);
  const mode = (options.clock ?? params.get("clock")) === "fixed" ? "fixed" : "real";
  const textScale = Number(options.textScale ?? params.get("text") ?? 1) || 1;
  const checkLegality = options.checkLegality !== false;
  let level = options.level ?? game.level ?? params.get("level") ?? null;
  const build = options.build ?? game.build ?? "dev";

  const rng = createStreams(seed);
  if (options.seedMathRandom && target.Math) target.Math.random = rng("math");
  const root = target.document?.documentElement;
  if (root?.style && textScale !== 1) root.style.fontSize = `${textScale * 100}%`;

  let halted = null;
  let replaying = false;
  const events = [];
  const invariants = [...(game.invariants ?? [])];

  const stateWithKey = () => {
    const state = game.state();
    if (state && typeof state === "object" && state.key === undefined && typeof game.key === "function") {
      return { ...state, key: game.key() };
    }
    return state;
  };
  const key = () => String(stateWithKey()?.key ?? "");
  const push = (event) => { const row = { i: events.length, at_ms: ms(clock.now()), ...event }; events.push(row); return row; };

  function violate(id, message) {
    const row = push({ kind: "violation", id, message });
    if (halted) return;
    halted = { id, message, i: row.i, at_ms: row.at_ms };
    clock.stop();
    const failure = { ...halted, trace: trace.export() };
    target.__gameFailure = failure;
    if (!replaying) target.console?.error?.(`[harness] invariant ${id} failed: ${message}`);
    options.onViolation?.(failure);
  }

  function runInvariants() {
    if (halted) return;
    for (const item of invariants) {
      let result;
      try { result = item.check(); } catch (error) { result = `check threw: ${error?.message ?? error}`; }
      if (result !== true) { violate(item.id, typeof result === "string" ? result : "check did not return true"); return; }
    }
  }

  // Draw counters for any WebGL engine. Installed before the engine makes its context is not
  // needed: the prototypes are patched, so a context made earlier is counted too.
  const gl = options.countDraws !== false && (target.WebGLRenderingContext || target.WebGL2RenderingContext)
    ? instrumentWebGL(target, { now: () => clock.now() }) : null;

  const clock = createClock({
    mode,
    stepMs: options.stepMs ?? game.stepMs ?? STEP_MS,
    target,
    patch: options.patch,
    loading: true,           // timers stay real until ready resolves: three's compileAsync and audio decoders poll with setTimeout
    step: typeof game.step === "function" ? (dt) => game.step(dt) : undefined,
    render: typeof game.render === "function" ? (alpha) => game.render(alpha) : undefined,
    afterAdvance: runInvariants,
    afterFrame: gl ? () => gl.endFrame() : undefined,
  });

  // Contract (a)/(b): randomness comes from the named streams. In fixed mode an unseeded draw is
  // replaced by a seeded one and recorded as a violation, so the run fails every time rather than
  // only when the two captures happen to differ. Two kinds of caller get seeded draws without a
  // violation: a function named in allowRandom (three.js generateUUID by default), and a library
  // calling itself, where the caller and its caller both sit in a file matching allowLibraries
  // (three.js by default: node_modules/three/, or a three-*.js chunk in a build). A game that
  // calls a library's random helper directly is still caught, because its own frame comes second.
  if (mode === "fixed" && !options.seedMathRandom && options.patch?.random !== false) {
    const allow = options.allowRandom ?? ["generateUUID"];
    const libraries = options.allowLibraries ?? [/\/node_modules\/three\//, /\/three[-.][\w.-]*\.m?js\b/,
      /\/node_modules\/phaser\//, /\/phaser[-.][\w.-]*\.m?js\b/];
    const draws = rng("unseeded");
    const allowed = () => {
      // Frames: Error, allowed, flag, the patched function, then the caller and its caller.
      // Native frames (String.replace calling a library's callback) are skipped.
      const [caller = "", outer = ""] = String(new Error().stack ?? "").split("\n").slice(4)
        .filter((frame) => !/\(<anonymous>\)\s*$|\(native\)\s*$/.test(frame));
      if (allow.some((name) => caller.includes(name))) return true;
      const inLibrary = (frame) => libraries.some((pattern) => pattern.test(frame));
      return inLibrary(caller) && inLibrary(outer);
    };
    const flag = (what) => {
      if (allowed()) return;
      if (!events.some((event) => event.kind === "violation" && event.id === "unseeded-random")) {
        violate("unseeded-random", `${what} was called; draw from __game.rng(name) instead`);
      }
    };
    if (target.Math) {
      const original = target.Math.random;
      target.Math.random = () => { flag("Math.random()"); return draws(); };
      target.Math.random.original = original;
    }
    const crypto = target.crypto;
    if (crypto?.getRandomValues) {
      const patched = (array) => {
        flag("crypto.getRandomValues()");
        const bytes = new Uint8Array(array.buffer, array.byteOffset, array.byteLength);
        for (let i = 0; i < bytes.length; i += 1) bytes[i] = Math.floor(draws() * 256);
        return array;
      };
      try { crypto.getRandomValues = patched; } catch { Object.defineProperty(crypto, "getRandomValues", { value: patched, configurable: true, writable: true }); }
    }
  }

  // Acts run one at a time. A game whose rules live in a worker returns a promise from act();
  // the event is recorded, and the invariants run, when the reply lands. In fixed mode the
  // clock does not move while a reply is awaited, so the trace stays engine-timed.
  let queue = null;   // the tail of the acts in flight, or null
  let pending = 0;    // acts queued or awaiting their reply

  function track(promise) {
    pending += 1;
    // finally runs before the caller's await resumes, so pending and idle() are current for it.
    const done = promise.finally(() => { pending -= 1; if (queue === tail) queue = null; });
    const tail = done.then(() => {}, () => {});
    queue = tail;
    return done;
  }

  function act(action) {
    if (queue) return track(queue.then(() => actNow(action)));
    const result = actNow(action);
    return isThenable(result) ? track(result) : result;
  }

  function actNow(action) {
    if (halted) return { ok: false, reason: `halted by ${halted.id}`, key: key() };
    const legalBefore = checkLegality ? isLegalAction(game.legalActions(), action, game.isLegal?.bind(game)) : null;
    const finish = (ok, reason) => {
      const after = key();
      const event = { kind: "action", action, result: ok ? "accepted" : "refused" };
      if (!ok) event.reason = reason;
      event.key = after;
      push(event);
      if (legalBefore === false && ok) violate("accepted-illegal-action", `${JSON.stringify(action)} was accepted and is not in legalActions()`);
      else if (legalBefore === true && !ok) violate("refused-legal-action", `${JSON.stringify(action)} is in legalActions() and was refused: ${reason}`);
      runInvariants();
      if (!halted) wake("act");
      return ok ? { ok, key: after } : { ok, reason, key: after };
    };
    const verdict = (result) => {
      if (result === false) return [false, "refused"];
      if (result && typeof result === "object" && result.ok === false) return [false, result.reason ?? "refused"];
      return [true];
    };
    const refusal = (error) => {
      if (!(error instanceof RangeError)) throw error;
      return [false, error.message || "refused"];
    };
    let result;
    try { result = game.act(action); } catch (error) { return finish(...refusal(error)); }
    if (!isThenable(result)) return finish(...verdict(result));
    return Promise.resolve(result).then(verdict, refusal).then(([ok, reason]) => finish(ok, reason));
  }

  // Render on demand. A game that draws only when something changed reports idle() true when it
  // has nothing to draw; wake(reason) asks it to draw now. The harness wakes it after every act
  // and on invalidate(), and tools wait on settled() instead of a fixed number of frames.
  function wake(reason) { if (typeof game.wake === "function") game.wake(reason); }
  function idle() {
    if (pending) return false;
    return typeof game.idle === "function" ? Boolean(game.idle()) : null;
  }
  async function settled({ maxMs = 10000 } = {}) {
    while (queue) await queue;
    let waited = 0;
    if (clock.mode === "fixed") {
      while (idle() === false && waited < maxMs && !halted) { clock.advance(clock.stepMs); waited += clock.stepMs; }
    } else {
      const started = clock.real.now();
      while (idle() === false && clock.real.now() - started < maxMs && !halted) {
        await new Promise((next) => (clock.real.requestAnimationFrame ?? ((fn) => clock.real.setTimeout(fn, 16)))(next));
      }
      waited = clock.real.now() - started;
    }
    return { idle: idle(), waited_ms: ms(waited), at_ms: ms(clock.now()), frames: gl ? gl.frames : null };
  }
  const renderStats = () => (gl ? gl.snapshot() : null);

  const trace = {
    events,
    checkpoint(label) {
      const event = { kind: "checkpoint", key: key() };
      if (label !== undefined) event.label = String(label);
      return push(event);
    },
    export() {
      return JSON.stringify({ version: TRACE_VERSION, build, seed, level, events });
    },
    /**
     * Reset the game and re-apply a recorded trace. ok is true when every checkpoint and
     * action reproduces its recorded result and key and every recorded violation fires
     * again. violations lists what fired during the replay.
     */
    async replay(json) {
      const recorded = typeof json === "string" ? JSON.parse(json) : json;
      if (recorded?.version !== TRACE_VERSION) throw new RangeError(`unsupported trace version ${recorded?.version}`);
      if (typeof game.reset !== "function") throw new TypeError("trace.replay needs game.reset(seed, level)");
      const replaySeed = toUint32(recorded.seed, seed);
      seed = replaySeed;
      level = recorded.level ?? level;
      replaying = true;
      try {
        halted = null;
        delete target.__gameFailure;
        events.length = 0;
        rng.reset(replaySeed);
        clock.reset();
        clock.start();
        await game.reset(replaySeed, level);   // a worker-backed game may reset asynchronously
        const violations = [];
        let firstDivergence;
        const diverge = (i) => { if (firstDivergence === undefined) firstDivergence = i; };
        const fired = () => {
          for (const event of events) {
            if (event.kind === "violation" && !violations.some((v) => v.i === event.i)) {
              violations.push({ i: event.i, id: event.id, message: event.message });
            }
          }
        };
        for (const event of recorded.events ?? []) {
          if (halted) {
            if (event.kind !== "violation" || !violations.some((v) => v.id === event.id)) diverge(event.i);
            continue;
          }
          if (clock.mode === "fixed" && event.at_ms > clock.now() + 1e-6) clock.advance(event.at_ms - clock.now());
          fired();
          if (event.kind === "checkpoint") {
            if (key() !== event.key) diverge(event.i);
            if (!halted) push({ kind: "checkpoint", key: key(), ...(event.label !== undefined ? { label: event.label } : {}) });
          } else if (event.kind === "action" && !halted) {
            const result = await act(event.action);
            fired();
            if ((result.ok ? "accepted" : "refused") !== event.result || (event.key !== undefined && result.key !== event.key)) diverge(event.i);
          } else if (event.kind === "violation") {
            if (!violations.some((v) => v.id === event.id)) diverge(event.i);
          }
        }
        fired();
        if (clock.mode === "fixed" && !halted) clock.advance(0);
        const result = { ok: firstDivergence === undefined, violations };
        if (firstDivergence !== undefined) result.firstDivergence = firstDivergence;
        return result;
      } finally {
        replaying = false;
      }
    },
  };

  function sceneReport() {
    const base = (typeof game.sceneReport === "function" ? game.sceneReport() : null) ?? {};
    // three.js keeps per-frame counts in renderer.info; every other engine is counted at the WebGL calls.
    const info = game.renderer?.info ?? options.renderer?.info;
    const counted = gl?.frames ? gl : null;
    const report = {
      ...base,
      version: SCENE_REPORT_VERSION,
      viewport: base.viewport ?? [target.innerWidth ?? 0, target.innerHeight ?? 0],
      text_scale: textScale,
      draw_calls: base.draw_calls ?? info?.render?.calls ?? info?.render?.drawCalls ?? counted?.draw_calls ?? 0,
      triangles: base.triangles ?? info?.render?.triangles ?? counted?.triangles ?? 0,
      programs: base.programs ?? (Array.isArray(info?.programs) ? info.programs.length : counted?.programs ?? 0),
      materials: base.materials ?? [],
      entities: base.entities ?? [],
      // A renderer-side report (look-kit) knows nothing of the DOM: an absent or empty list is filled here.
      ui: base.ui?.length ? base.ui : collectUi(target.document),
      ax: base.ax ?? collectAx(target.document),
    };
    return report;
  }

  const fonts = target.document?.fonts?.ready;
  const ready = Promise.all([game.ready, fonts]).then(() => {
    clock.loaded();
    if (!events.length) trace.checkpoint("start");
    if (clock.mode === "fixed") clock.advance(0); // draw the first frame under the engine clock
  });

  const harness = {
    get seed() { return seed; },
    clock,
    rng,
    textScale,
    state: stateWithKey,
    legalActions: () => game.legalActions(),
    /** Is this action legal now? Discrete entries match exactly; $range templates by range and game.isLegal. */
    isLegal: (action) => isLegalAction(game.legalActions(), action, game.isLegal?.bind(game)),
    act,
    invariants,
    trace,
    sceneReport,
    ready,
    /** Kit extension: what the game is asking for now, or null. { prompt, hotspot, expects } */
    guidance: () => (typeof game.guidance === "function" ? game.guidance() ?? null : null),
    /** Kit extension: 0 decided to 1 knife edge, for run-row slices; null when the game has no measure. */
    tension: () => (typeof game.tension === "function" ? game.tension() : null),
    /** Render on demand: true when the game has nothing to draw, false while it draws or a reply is due, null when it does not say. */
    idle,
    /** Wait for pending acts, then (fixed clock: advance step by step) until idle() is not false. */
    settled,
    /** Something outside an act changed what is on screen (a rules reply, a resize): ask the game to draw. */
    invalidate: (reason = "invalidate") => wake(reason),
    /** Frames drawn, last frame's draw calls and triangles, live programs: counted at the WebGL calls. Null without WebGL. */
    renderStats,
    get pending() { return pending; },
    get halted() { return halted; },
    get level() { return level; },
    build,
  };
  if (options.expose !== false) target.__game = harness;
  return harness;
}

export default installHarness;
