// Engine-neutral render counters. WebGL draw and clear calls are counted on the context
// prototypes, so any engine (Phaser, PixiJS, three.js, a hand-written renderer) is counted
// whenever its context was made. A frame is the run of calls up to the next microtask
// checkpoint (an engine renders a frame synchronously inside one requestAnimationFrame
// callback, and microtasks run between callbacks) or up to endFrame(), which the fixed
// clock calls after each frame it runs, since one advance() runs many frames in one task.

const STATS = Symbol.for("gd-harness.gl-stats");

const TRIANGLES = 4, TRIANGLE_STRIP = 5, TRIANGLE_FAN = 6;
function triangles(mode, count, instances = 1) {
  if (mode === TRIANGLES) return Math.floor(count / 3) * instances;
  if (mode === TRIANGLE_STRIP || mode === TRIANGLE_FAN) return Math.max(0, count - 2) * instances;
  return 0;
}

/**
 * Patch the WebGL prototypes on target once and return the shared counters.
 * frames: frames that drew or cleared. draw_calls, triangles: the last such frame.
 * programs: programs alive now. total_draw_calls: since install. last_frame_ms: clock time of the last frame.
 */
export function instrumentWebGL(target = globalThis, { now = () => 0 } = {}) {
  if (target[STATS]) { target[STATS].now = now; return target[STATS].public; }
  const state = { now, open: null, frames: 0, last: { draw_calls: 0, triangles: 0 }, programs: 0, total: 0, lastAt: null };
  const close = () => { if (state.open) { state.last = state.open; state.open = null; } };
  const frame = () => {
    if (!state.open) {
      state.open = { draw_calls: 0, triangles: 0 };
      state.frames += 1;
      state.lastAt = state.now();
      (target.queueMicrotask ?? ((fn) => Promise.resolve().then(fn)))(close);
    }
    return state.open;
  };
  const counted = (mode, count, instances) => {
    const open = frame();
    open.draw_calls += 1;
    open.triangles += triangles(mode, count, instances);
    state.total += 1;
  };
  for (const name of ["WebGLRenderingContext", "WebGL2RenderingContext"]) {
    const proto = target[name]?.prototype;
    if (!proto) continue;
    const wrap = (method, before) => {
      // Own methods only: a prototype that inherits from the other must not count a call twice.
      if (!Object.prototype.hasOwnProperty.call(proto, method)) return;
      const original = proto[method];
      if (typeof original !== "function") return;
      proto[method] = function (...args) { before(args); return original.apply(this, args); };
    };
    wrap("drawArrays", ([mode, , count]) => counted(mode, count, 1));
    wrap("drawElements", ([mode, count]) => counted(mode, count, 1));
    wrap("drawArraysInstanced", ([mode, , count, instances]) => counted(mode, count, instances));
    wrap("drawElementsInstanced", ([mode, count, , , instances]) => counted(mode, count, instances));
    wrap("drawRangeElements", ([mode, , , count]) => counted(mode, count, 1));
    wrap("clear", () => { frame(); });
    wrap("createProgram", () => { state.programs += 1; });
    wrap("deleteProgram", ([program]) => { if (program) state.programs = Math.max(0, state.programs - 1); });
  }
  const read = {
    get frames() { return state.frames; },
    get draw_calls() { return (state.open ?? state.last).draw_calls; },
    get triangles() { return (state.open ?? state.last).triangles; },
    get programs() { return state.programs; },
    get total_draw_calls() { return state.total; },
    get last_frame_ms() { return state.lastAt; },
    /** Close the open frame now. */
    endFrame: close,
    snapshot() {
      return { frames: read.frames, draw_calls: read.draw_calls, triangles: read.triangles, programs: read.programs,
        total_draw_calls: read.total_draw_calls, last_frame_ms: read.last_frame_ms };
    },
  };
  Object.defineProperty(target, STATS, { value: { public: read, set now(fn) { state.now = fn; } }, configurable: true });
  return read;
}
