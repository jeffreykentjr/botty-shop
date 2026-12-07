// Named, seeded random streams. Each stream is seeded from the session seed and
// the stream name, so drawing from "fx" never moves "sim".

/** FNV-1a over the seed bytes then the stream name; returns a uint32. */
export function streamSeed(seed, stream) {
  let h = 0x811c9dc5;
  const mix = (byte) => { h = Math.imul(h ^ byte, 0x01000193) >>> 0; };
  for (let shift = 0; shift < 32; shift += 8) mix((seed >>> shift) & 0xff);
  for (const char of String(stream)) {
    const code = char.codePointAt(0);
    mix(code & 0xff); mix((code >>> 8) & 0xff); mix((code >>> 16) & 0xff);
  }
  // Final avalanche so neighbouring seeds give unrelated streams.
  h ^= h >>> 16; h = Math.imul(h, 0x85ebca6b) >>> 0;
  h ^= h >>> 13; h = Math.imul(h, 0xc2b2ae35) >>> 0;
  return (h ^ (h >>> 16)) >>> 0;
}

/** mulberry32: a 32-bit state generator returning floats in [0, 1). */
export function mulberry32(seed) {
  let a = seed >>> 0;
  return function next() {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** A set of named streams for one seed. The same name returns the same generator. */
export function createStreams(seed) {
  let base = seed >>> 0;
  let streams = new Map();
  function rng(stream) {
    const name = String(stream);
    if (!streams.has(name)) streams.set(name, mulberry32(streamSeed(base, name)));
    return streams.get(name);
  }
  /** Reseed every stream; generators handed out earlier are discarded. */
  rng.reset = (seed = base) => { base = seed >>> 0; streams = new Map(); };
  rng.names = () => [...streams.keys()];
  return rng;
}

export function toUint32(value, fallback = 1) {
  const n = Number(value);
  return Number.isFinite(n) ? (Math.trunc(n) >>> 0) : (fallback >>> 0);
}
