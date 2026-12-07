// Sound. One-shots are Kenney CC0 recordings (assets/audio, cut and gained by
// tools/sounds.py). The engine, tire squeal, grass rumble and wind are
// synthesized here so they follow speed, load and slip continuously.
export function createAudio(sounds, rng) {
  const AC = globalThis.AudioContext || globalThis.webkitAudioContext;
  const ctx = AC ? new AC({ latencyHint: "interactive" }) : null;
  const log = [];
  const state = { muted: false, unlocked: false, ready: false };
  if (!ctx) return { play: () => {}, setEngine: () => {}, setMuted: () => {}, log, state, load: async () => {}, unlock: () => {} };

  const master = ctx.createGain();
  const comp = ctx.createDynamicsCompressor();
  comp.threshold.value = -10; comp.ratio.value = 4; comp.attack.value = 0.003; comp.release.value = 0.2;
  master.connect(comp).connect(ctx.destination);
  const bus = (g) => { const n = ctx.createGain(); n.gain.value = g; n.connect(master); return n; };
  const sfx = bus(0.9), ui = bus(0.7), engineBus = bus(0.55), tires = bus(0.6);

  const buffers = {};
  async function load() {
    await Promise.all(Object.entries(sounds).map(async ([event, urls]) => {
      buffers[event] = await Promise.all(urls.map(async (u) => ctx.decodeAudioData(await (await fetch(u)).arrayBuffer())));
    }));
    state.ready = true;
  }
  const last = {};
  function play(event, { detune = 0, gain = 1, variant = false } = {}) {
    log.push({ event, at: ctx.currentTime });
    if (log.length > 200) log.shift();
    const list = buffers[event];
    if (!list || state.muted || ctx.state !== "running") return;
    // Never repeat the variant that just played.
    let i = Math.floor(rng() * list.length);
    if (list.length > 1 && i === last[event]) i = (i + 1) % list.length;
    last[event] = i;
    const src = ctx.createBufferSource();
    src.buffer = list[i];
    src.playbackRate.value = Math.pow(2, (detune * 0.6 + (variant ? -1.5 : 0)) / 12);
    const g = ctx.createGain();
    g.gain.value = gain * Math.pow(10, ((rng() - 0.5) * 3) / 20);
    src.connect(g).connect(event.startsWith("ui") || event.startsWith("lap") || event === "checkpoint" ? ui : sfx);
    src.start();
  }

  // Seeded noise for the loops.
  const noise = ctx.createBuffer(1, ctx.sampleRate * 2, ctx.sampleRate);
  const data = noise.getChannelData(0);
  for (let i = 0; i < data.length; i++) data[i] = rng() * 2 - 1;
  const noiseSource = () => { const s = ctx.createBufferSource(); s.buffer = noise; s.loop = true; s.start(); return s; };

  // Engine: firing pulses (saw), the half-order lope (square) and a detuned
  // second harmonic, soft-clipped and low-passed; load opens the filter.
  const shaper = ctx.createWaveShaper();
  const curve = new Float32Array(1024);
  for (let i = 0; i < 1024; i++) { const x = (i / 1023) * 2 - 1; curve[i] = Math.tanh(2.2 * x); }
  shaper.curve = curve;
  const engineFilter = ctx.createBiquadFilter();
  engineFilter.type = "lowpass"; engineFilter.Q.value = 3;
  const engineGain = ctx.createGain(); engineGain.gain.value = 0;
  shaper.connect(engineFilter).connect(engineGain).connect(engineBus);
  const osc = (type, gain) => { const o = ctx.createOscillator(); o.type = type; const g = ctx.createGain(); g.gain.value = gain; o.connect(g).connect(shaper); o.start(); return o; };
  const o1 = osc("sawtooth", 0.32), o2 = osc("square", 0.16), o3 = osc("sawtooth", 0.1);
  o3.detune.value = 9;
  const intake = ctx.createBiquadFilter(); intake.type = "bandpass"; intake.Q.value = 1.4;
  const intakeGain = ctx.createGain(); intakeGain.gain.value = 0;
  noiseSource().connect(intake).connect(intakeGain).connect(engineBus);

  // Tire squeal: narrow band noise, wobbling in pitch; grass: low rumble; wind with speed.
  const squeal = ctx.createBiquadFilter(); squeal.type = "bandpass"; squeal.Q.value = 9; squeal.frequency.value = 950;
  const squealBody = ctx.createBiquadFilter(); squealBody.type = "bandpass"; squealBody.Q.value = 1.2; squealBody.frequency.value = 1800;
  const squealGain = ctx.createGain(); squealGain.gain.value = 0;
  const sq = noiseSource();
  sq.connect(squeal).connect(squealGain);
  sq.connect(squealBody).connect(squealGain);
  squealGain.connect(tires);
  const rumble = ctx.createBiquadFilter(); rumble.type = "lowpass"; rumble.frequency.value = 180;
  const rumbleGain = ctx.createGain(); rumbleGain.gain.value = 0;
  noiseSource().connect(rumble).connect(rumbleGain).connect(tires);
  const wind = ctx.createBiquadFilter(); wind.type = "lowpass"; wind.frequency.value = 500;
  const windGain = ctx.createGain(); windGain.gain.value = 0.004;
  noiseSource().connect(wind).connect(windGain).connect(sfx);

  // Five-speed box: rpm climbs through each gear and drops on the shift.
  const GEARS = [0, 0.18, 0.36, 0.56, 0.78, 1.0];
  let gear = 1;
  function rpmFor(speedFrac) {
    while (gear < 5 && speedFrac > GEARS[gear] * 0.98) gear++;
    while (gear > 1 && speedFrac < GEARS[gear - 1] * 0.85) gear--;
    const lo = GEARS[gear - 1], hi = GEARS[gear];
    const inGear = Math.min(1, Math.max(0, (speedFrac - lo * 0.7) / (hi - lo * 0.7)));
    return 1000 + inGear * 5800;
  }
  /** Called every frame while driving. on=false fades it to idle-off (garage). */
  function setEngine({ on, speed, vmax, throttle, slip, grass }) {
    const t = ctx.currentTime, k = 0.05;
    const frac = Math.min(1, Math.abs(speed) / vmax);
    const rpm = on ? rpmFor(frac) : 900;
    const f = rpm / 30;
    o1.frequency.setTargetAtTime(f, t, k);
    o2.frequency.setTargetAtTime(f / 2, t, k);
    o3.frequency.setTargetAtTime(f * 2, t, k);
    const load = Math.max(0, throttle);
    engineFilter.frequency.setTargetAtTime(260 + load * 1700 + rpm * 0.16, t, 0.08);
    engineGain.gain.setTargetAtTime(on ? 0.16 + 0.16 * load + 0.08 * frac : 0.0, t, 0.08);
    intake.frequency.setTargetAtTime(400 + rpm * 0.25, t, k);
    intakeGain.gain.setTargetAtTime(on ? 0.05 * load * (0.4 + frac) : 0, t, 0.1);
    const s = on ? Math.max(0, Math.min(1, (slip - 0.12) / 0.35)) * Math.min(1, Math.abs(speed) / 8) * (1 - grass) : 0;
    squealGain.gain.setTargetAtTime(0.55 * s, t, 0.04);
    squeal.frequency.setTargetAtTime(850 + 180 * Math.sin(t * 23) + 120 * s, t, 0.02);
    rumbleGain.gain.setTargetAtTime(on ? 0.5 * grass * Math.min(1, Math.abs(speed) / 10) : 0, t, 0.06);
    windGain.gain.setTargetAtTime(0.004 + 0.05 * frac * frac, t, 0.2);
    state.rpm = rpm; state.gear = gear; state.squeal = s;
  }

  function unlock() {
    if (ctx.state !== "running") ctx.resume().catch(() => {});
    state.unlocked = true;
  }
  for (const type of ["pointerdown", "keydown", "touchstart"]) globalThis.addEventListener?.(type, unlock, { passive: true });

  function setMuted(m) {
    state.muted = m;
    master.gain.setTargetAtTime(m ? 0 : 1, ctx.currentTime, 0.03);
  }
  return { play, setEngine, setMuted, load, log, state, unlock, ctx };
}
