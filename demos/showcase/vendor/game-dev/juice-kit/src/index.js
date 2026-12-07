// juice-kit core. No dependencies. Time comes from update() or the supplied clock; randomness from the supplied rng.
// All durations are milliseconds. Call update() once per rendered frame and step
// the simulation by the value it returns.

import { easings, resolveEase } from "./easing.js";
import { createNoise, mulberry32 } from "./noise.js";
import { CHANNELS, LIMITS, TIERS, tierNumber } from "./tiers.js";
import { effective, formatProblems, lintEvents } from "./lint.js";

export { easings, resolveEase, createNoise, mulberry32, CHANNELS, LIMITS, TIERS, tierNumber, lintEvents };

const DEG = Math.PI / 180;
const clamp = (value, lo, hi) => (value < lo ? lo : value > hi ? hi : value);
const LOG_SIZE = 256;

export const SHAKE_DEFAULTS = Object.freeze({
  exponent: 2,        // 2 or 3
  frequencyHz: 12,    // noise speed
  maxAngleDeg: 1.5,   // 3D: pitch and yaw at full shake
  maxRollDeg: 1.5,    // 2D and 3D: roll at full shake
  maxOffsetPx: 12,    // 2D: translation at full shake (DESIGN.md motion.shake_max_px)
  kickMs: 120,        // recovery time of a directional kick
});

export const DEFAULTS = Object.freeze({ squashMs: 180, flashMs: 80, pulseMs: 400, rollMs: 400 });

/** Shake fraction for a trauma value: trauma squared or cubed. */
export function shakeFromTrauma(trauma, exponent = SHAKE_DEFAULTS.exponent) {
  return Math.pow(clamp(trauma, 0, 1), exponent);
}

export function createJuice(options = {}) {
  const rng = options.rng ?? mulberry32(1);
  const clock = options.clock ?? null;
  const tiers = options.tiers ?? TIERS;
  const limits = Object.freeze({ ...LIMITS, ...options.limits });
  const tokens = options.tokens ?? {};
  const shakeCfg = {
    ...SHAKE_DEFAULTS,
    ...(Number.isFinite(tokens.shake_max_px) ? { maxOffsetPx: tokens.shake_max_px } : {}),
    ...options.shake,
  };
  if (shakeCfg.exponent !== 2 && shakeCfg.exponent !== 3) {
    throw new RangeError("juice-kit: shake.exponent must be 2 or 3");
  }
  if (typeof rng !== "function") throw new TypeError("juice-kit: rng must be a function returning [0, 1)");
  const noise = createNoise(rng);

  let reduceMotion = Boolean(options.reduceMotion);
  let t = 0;            // presentation time: always advances
  let simT = 0;         // simulation time: held by hit pause
  let lastNow = null;
  let trauma = 0;
  let pauseLeft = 0;
  let pauseScale = 0;
  let nextId = 1;
  let fired = 0;
  let flashesDropped = 0;
  let tweens = [];
  let timers = [];
  const flashTimes = [];
  const kickState = { x: 0, y: 0, amount: 0, age: 0 };
  const events = Object.create(null);
  const listeners = new Set();
  const log = [];
  const squashBase = new WeakMap();
  const rollValue = new WeakMap();
  if (typeof options.onCue === "function") listeners.add(options.onCue);

  // ---- time -------------------------------------------------------------

  function update(dt) {
    if (dt === undefined) {
      if (!clock) throw new TypeError("juice-kit: update() needs dt in ms or a clock passed to createJuice");
      const now = clock.now();
      dt = lastNow === null ? 0 : now - lastNow;
      lastNow = now;
    }
    if (!(dt >= 0) || !Number.isFinite(dt)) throw new RangeError(`juice-kit: update(dt) needs a finite dt >= 0; got ${dt}`);
    const held = Math.min(pauseLeft, dt);
    const simDt = held * pauseScale + (dt - held);
    pauseLeft -= held;
    t += dt;
    simT += simDt;
    trauma = Math.max(0, trauma - (limits.traumaDecayPerSec * dt) / 1000);
    if (kickState.amount > 0) {
      kickState.age += dt;
      if (kickState.age >= shakeCfg.kickMs) kickState.amount = 0;
    }
    runTimers(dt, simDt);
    runTweens(dt, simDt);
    return simDt;
  }

  function runTimers(dt, simDt) {
    if (timers.length === 0) return;
    const due = [];
    for (const timer of timers) {
      timer.left -= timer.sim ? simDt : dt;
      if (timer.left <= 1e-9) due.push(timer);
    }
    if (due.length === 0) return;
    timers = timers.filter((timer) => timer.left > 1e-9);
    due.sort((a, b) => a.left - b.left || a.id - b.id);
    for (const timer of due) if (!timer.cancelled) timer.fn();
  }

  function runTweens(dt, simDt) {
    if (tweens.length === 0) return;
    const finished = [];
    for (const tween of tweens.slice()) {
      if (tween.done) continue;
      let step = tween.sim ? simDt : dt;
      if (tween.delay > 0) {
        const wait = Math.min(tween.delay, step);
        tween.delay -= wait;
        step -= wait;
        if (tween.delay > 0) continue;
      }
      if (!tween.started) startTween(tween);
      tween.age += step;
      if (tween.age >= tween.ms) {
        tween.apply(tween.to);
        tween.done = true;
        finished.push(tween);
      } else {
        tween.apply(tween.from + (tween.to - tween.from) * tween.ease(tween.age / tween.ms));
      }
    }
    if (finished.length) {
      tweens = tweens.filter((tween) => !tween.done);
      for (const tween of finished) tween.onDone?.();
    }
  }

  function startTween(tween) {
    tween.started = true;
    if (tween.from === undefined) tween.from = tween.read();
  }

  function addTween(spec) {
    const tween = {
      id: nextId++, age: 0, done: false, started: false, cancelled: false,
      from: spec.from, to: spec.to, ms: Math.max(0, spec.ms), ease: resolveEase(spec.ease ?? "outCubic"),
      apply: spec.apply, read: spec.read, delay: Math.max(0, spec.delay ?? 0), sim: Boolean(spec.sim),
      onDone: spec.onDone, owner: spec.owner, key: spec.key,
    };
    if (spec.owner !== undefined) {
      for (const other of tweens) {
        if (!other.done && other.owner === spec.owner && other.key === spec.key) {
          other.done = true;
          other.cancelled = true;
        }
      }
      tweens = tweens.filter((other) => !other.done);
    }
    const handle = {
      get done() { return tween.done; },
      get cancelled() { return tween.cancelled; },
      cancel() {
        if (tween.done) return;
        tween.done = true;
        tween.cancelled = true;
        tweens = tweens.filter((other) => other !== tween);
      },
      finish() {
        if (tween.done) return;
        tween.apply(tween.to);
        tween.done = true;
        tweens = tweens.filter((other) => other !== tween);
        tween.onDone?.();
      },
    };
    if (tween.ms === 0 && tween.delay === 0) {
      startTween(tween);
      tween.apply(tween.to);
      tween.done = true;
      tween.onDone?.();
      return handle;
    }
    if (tween.delay === 0) startTween(tween);
    tweens.push(tween);
    return handle;
  }

  /** Ease obj[prop] to `to` over `ms`. A new tween on the same obj and prop replaces the old one. */
  function tween(obj, prop, to, ms, ease = "outCubic", opts = {}) {
    if (obj === null || (typeof obj !== "object" && typeof obj !== "function")) {
      throw new TypeError("juice-kit: tween target must be an object");
    }
    if (!Number.isFinite(to)) throw new RangeError("juice-kit: tween `to` must be a finite number");
    return addTween({
      from: opts.from, to, ms, ease, delay: opts.delay, sim: opts.sim, onDone: opts.onDone,
      owner: obj, key: prop,
      read: () => Number(obj[prop]) || 0,
      apply: (value) => { obj[prop] = value; },
    });
  }

  /** Call fn once after `ms`. Pass { sim: true } to count simulation time, which a hit pause holds. */
  function after(ms, fn, opts = {}) {
    const timer = { id: nextId++, left: Math.max(0, ms), fn, sim: Boolean(opts.sim), cancelled: false };
    timers.push(timer);
    return {
      cancel() {
        timer.cancelled = true;
        timers = timers.filter((other) => other !== timer);
      },
    };
  }

  // ---- shake ------------------------------------------------------------

  function addTrauma(amount) {
    if (!Number.isFinite(amount)) throw new RangeError("juice-kit: addTrauma needs a finite number");
    trauma = clamp(trauma + amount, 0, 1);
    return trauma;
  }

  const shakeAmount = () => (reduceMotion ? 0 : Math.pow(trauma, shakeCfg.exponent));

  function kickOffset() {
    if (reduceMotion || kickState.amount <= 0) return { x: 0, y: 0 };
    const left = kickState.amount * (1 - easings.outCubic(clamp(kickState.age / shakeCfg.kickMs, 0, 1)));
    return { x: kickState.x * left, y: kickState.y * left };
  }

  /** 2D: translation in pixels plus a roll angle in radians. */
  function shake2d() {
    const amount = shakeAmount();
    const phase = (t / 1000) * shakeCfg.frequencyHz;
    const kicked = kickOffset();
    return {
      x: shakeCfg.maxOffsetPx * (amount * noise(phase, 0) + kicked.x) + 0,
      y: shakeCfg.maxOffsetPx * (amount * noise(phase, 1) + kicked.y) + 0,
      angle: shakeCfg.maxRollDeg * DEG * amount * noise(phase, 2) + 0,
    };
  }

  /** 3D: rotation only, in radians. Translating a 3D camera can push it through walls. */
  function shake3d() {
    const amount = shakeAmount();
    const phase = (t / 1000) * shakeCfg.frequencyHz;
    const kicked = kickOffset();
    const max = shakeCfg.maxAngleDeg * DEG;
    return {
      pitch: max * (amount * noise(phase, 0) + kicked.y) + 0,
      yaw: max * (amount * noise(phase, 1) - kicked.x) + 0,
      roll: shakeCfg.maxRollDeg * DEG * amount * noise(phase, 2) + 0,
    };
  }

  /** Push the view along (x, y), then let it ease back. Pass the direction opposite to the shot. */
  function kick(x, y, amount = 0.5) {
    const length = Math.hypot(x, y);
    if (length === 0 || !(amount > 0)) return;
    kickState.x = x / length;
    kickState.y = y / length;
    kickState.amount = clamp(amount, 0, 1);
    kickState.age = 0;
  }

  // ---- hit pause --------------------------------------------------------

  /** Hold simulation time for `ms`. update() keeps returning scaled dt; tweens, shake and UI keep running. */
  function hitPause(ms, scale = 0) {
    if (!(ms > 0)) return 0;
    const length = Math.min(ms, limits.maxPauseMs);
    if (length >= pauseLeft) {
      pauseLeft = length;
      pauseScale = clamp(scale, 0, 1);
    }
    return pauseLeft;
  }

  // ---- squash -----------------------------------------------------------

  /**
   * Squash (amount > 0) or stretch (amount < 0) target.scale along one axis and
   * recover with an overshoot. The product of the scale components never changes.
   */
  function squash(target, amount, ms = DEFAULTS.squashMs, opts = {}) {
    const scale = target?.scale;
    if (!scale || !Number.isFinite(scale.x) || !Number.isFinite(scale.y)) {
      throw new TypeError("juice-kit: squash target needs a numeric scale.x and scale.y");
    }
    const axes = Number.isFinite(scale.z) ? ["x", "y", "z"] : ["x", "y"];
    const axis = opts.axis ?? "y";
    if (!axes.includes(axis)) throw new RangeError(`juice-kit: squash axis "${axis}" is not on the target`);
    let base = squashBase.get(target);
    if (!base) {
      base = { x: scale.x, y: scale.y, z: scale.z };
      squashBase.set(target, base);
    }
    const others = axes.filter((name) => name !== axis);
    const apply = (factor) => {
      const side = Math.pow(factor, -1 / others.length);
      scale[axis] = base[axis] * factor;
      for (const name of others) scale[name] = base[name] * side;
    };
    const start = 1 - clamp(amount, -0.9, 0.9);
    apply(start);
    return addTween({
      from: start, to: 1, ms, ease: opts.ease ?? "outBack", delay: opts.delay, sim: opts.sim,
      owner: target, key: "juice:squash", apply,
      onDone: () => {
        squashBase.delete(target);
        opts.onDone?.();
      },
    });
  }

  // ---- flash ------------------------------------------------------------

  function setChannel(target, name, value) {
    const setter = name === "flash" ? target.setFlash : target.setOutline;
    if (typeof setter === "function") setter.call(target, value);
    else target[name] = value;
  }

  /**
   * Confirm contact on a target. Normal: target.flash jumps to 1 and decays.
   * Reduce motion: no luminance step; target.outline rises and falls once.
   * Returns false when the per-second cap dropped the flash.
   */
  function flash(target, opts = {}) {
    if (!target || typeof target !== "object") throw new TypeError("juice-kit: flash target must be an object");
    const cap = reduceMotion ? limits.reducedPulsesPerSec : limits.flashesPerSec;
    while (flashTimes.length && t - flashTimes[0] >= 1000) flashTimes.shift();
    if (flashTimes.length >= cap) {
      flashesDropped += 1;
      return false;
    }
    flashTimes.push(t);
    if (reduceMotion) {
      setChannel(target, "outline", 0);
      addTween({
        from: 0, to: 1, ms: opts.pulseMs ?? DEFAULTS.pulseMs, ease: (x) => x,
        owner: target, key: "juice:outline",
        apply: (x) => setChannel(target, "outline", x >= 1 ? 0 : Math.sin(Math.PI * x)),
      });
    } else {
      setChannel(target, "flash", 1);
      addTween({
        from: 1, to: 0, ms: opts.ms ?? DEFAULTS.flashMs, ease: "outQuad",
        owner: target, key: "juice:flash",
        apply: (value) => setChannel(target, "flash", value),
      });
    }
    return true;
  }

  // ---- number roll ------------------------------------------------------

  /**
   * Roll a displayed number to `to`. Writes whole numbers (or opts.format(n)) to obj[prop]
   * and always ends on exactly `to`.
   */
  function roll(obj, prop, to, ms = DEFAULTS.rollMs, opts = {}) {
    if (!Number.isFinite(to)) throw new RangeError("juice-kit: roll `to` must be a finite number");
    let props = rollValue.get(obj);
    if (!props) {
      props = new Map();
      rollValue.set(obj, props);
    }
    const known = props.get(prop);
    const from = Number.isFinite(opts.from) ? opts.from : known !== undefined ? known : Number(obj[prop]) || 0;
    const step = opts.step ?? 1;
    const write = (value) => {
      const shown = value === to || !step ? value : Math.round(value / step) * step;
      props.set(prop, shown);
      obj[prop] = opts.format ? opts.format(shown) : shown;
    };
    return addTween({
      from, to, ms, ease: opts.ease ?? "outCubic", delay: opts.delay, onDone: opts.onDone,
      owner: obj, key: `juice:roll:${String(prop)}`, apply: write,
    });
  }

  // ---- action timing ----------------------------------------------------

  /**
   * Phase an action: anticipation, strike, recovery. Control returns at
   * controlAtMs while the follow-through runs on. Times count simulation time.
   */
  function act(spec = {}) {
    const anticipationMs = spec.anticipationMs ?? 0;
    const activeMs = spec.activeMs ?? 0;
    const recoveryMs = spec.recoveryMs ?? 0;
    const total = anticipationMs + activeMs + recoveryMs;
    const controlAtMs = clamp(spec.controlAtMs ?? anticipationMs + activeMs, 0, total);
    const status = { phase: anticipationMs > 0 ? "anticipation" : "active", control: false, done: false };
    const handles = [
      after(anticipationMs, () => { status.phase = "active"; spec.onStrike?.(); }, { sim: true }),
      after(anticipationMs + activeMs, () => { status.phase = "recovery"; }, { sim: true }),
      after(controlAtMs, () => { status.control = true; spec.onControl?.(); }, { sim: true }),
      after(total, () => { status.phase = "done"; status.done = true; spec.onDone?.(); }, { sim: true }),
    ];
    return {
      get phase() { return status.phase; },
      get control() { return status.control; },
      get done() { return status.done; },
      controlAtMs,
      totalMs: total,
      cancel() { for (const handle of handles) handle.cancel(); },
    };
  }

  // ---- events -----------------------------------------------------------

  /** Register events. Throws on a table the kit cannot run; the gate reports the design rules. */
  function defineEvents(table) {
    const structural = lintEvents(table, { tiers, limits }).filter((problem) => problem.structural);
    if (structural.length) {
      throw new RangeError(`juice-kit: bad event table\n  ${formatProblems(structural).join("\n  ")}`);
    }
    for (const [name, def] of Object.entries(table)) {
      events[name] = Object.freeze({ ...def, tier: tierNumber(def.tier) });
    }
    return events;
  }

  /**
   * Fire a named event. ctx: { target, at, direction, value }.
   * Applies the tier bundle, then hands a cue to every listener so the game
   * plays the sound and spawns the particles.
   */
  function fire(name, ctx = {}) {
    const def = events[name];
    if (!def) throw new RangeError(`juice-kit: no event named "${name}"; add it to defineEvents`);
    const tier = tiers[def.tier];
    const value = effective(def, tiers);
    // Two draws per fire, always, so the fx stream stays aligned whatever the event does.
    const variationDraw = rng();
    const detune = rng() * 2 - 1;
    const variant = def.vary !== false && variationDraw < limits.variationChance;

    if (value.trauma > 0) addTrauma(value.trauma);
    if (value.pauseMs > 0) hitPause(value.pauseMs);
    let flashed = false;
    const target = ctx.target;
    if (target && typeof target === "object") {
      if (value.squash !== 0 && target.scale && Number.isFinite(target.scale.x)) squash(target, value.squash);
      if (value.flashMs > 0) flashed = flash(target, { ms: value.flashMs });
    }
    if (value.kick > 0 && ctx.direction) kick(-ctx.direction.x, -ctx.direction.y, value.kick);

    const cue = {
      index: fired,
      event: name,
      tier: def.tier,
      tierName: tier.name,
      at: t,
      sound: def.sound ?? null,
      particles: def.particles ?? null,
      particleCount: def.particles ? value.particleCount : 0,
      text: def.text ?? null,
      variant,
      detune,
      position: ctx.at ?? null,
      value: ctx.value ?? null,
      trauma: value.trauma,
      pauseMs: Math.min(value.pauseMs, limits.maxPauseMs),
      flashed,
      reduced: reduceMotion,
    };
    fired += 1;
    log.push(cue);
    if (log.length > LOG_SIZE) log.shift();
    for (const listener of listeners) listener(cue, ctx);
    return cue;
  }

  /** Subscribe to cues. Returns an unsubscribe function. */
  function on(listener) {
    listeners.add(listener);
    return () => listeners.delete(listener);
  }

  // ---- housekeeping -----------------------------------------------------

  function clear() {
    for (const item of tweens) { item.done = true; item.cancelled = true; }
    for (const timer of timers) timer.cancelled = true;
    tweens = [];
    timers = [];
    trauma = 0;
    pauseLeft = 0;
    kickState.amount = 0;
    flashTimes.length = 0;
  }

  /** JSON-serializable snapshot for window.__game.state() and for tests. */
  function state() {
    return {
      t, simT, trauma, shake: shakeAmount(), pauseMs: pauseLeft, timeScale: pauseLeft > 0 ? pauseScale : 1,
      tweens: tweens.length, timers: timers.length, fired, flashesDropped, reduceMotion,
    };
  }

  return {
    update, tween, after, addTrauma, shake2d, shake3d, kick, hitPause, squash, flash, roll, act,
    defineEvents, fire, on, clear, state,
    setReduceMotion(value) { reduceMotion = Boolean(value); },
    get reduceMotion() { return reduceMotion; },
    get trauma() { return trauma; },
    get shake() { return shakeAmount(); },
    get timeScale() { return pauseLeft > 0 ? pauseScale : 1; },
    get time() { return t; },
    get simTime() { return simT; },
    get rng() { return rng; },
    get events() { return events; },
    get log() { return log; },
    tiers,
    limits,
    shakeConfig: Object.freeze({ ...shakeCfg }),
  };
}

/** Standalone form of juice.defineEvents for tables kept in their own module: validates and returns the table. */
export function defineEvents(table, options = {}) {
  const structural = lintEvents(table, options).filter((problem) => problem.structural);
  if (structural.length) {
    throw new RangeError(`juice-kit: bad event table\n  ${formatProblems(structural).join("\n  ")}`);
  }
  return table;
}

/** True when the browser asks for reduced motion. False outside a browser. */
export function prefersReducedMotion() {
  return typeof globalThis.matchMedia === "function"
    && globalThis.matchMedia("(prefers-reduced-motion: reduce)").matches;
}
