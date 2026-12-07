// Seeded RNG and smoothed 1D value noise. Shake samples the noise; it never reads raw random values per frame.

/** Small fast seeded generator returning floats in [0, 1). */
export function mulberry32(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const SIZE = 256;

/**
 * Build a noise function from an RNG. It draws exactly 256 values once, so the
 * number of RNG draws does not depend on how long the game runs.
 * noise(x, channel) is continuous in x, in [-1, 1], and differs per channel.
 */
export function createNoise(rng) {
  const table = new Float64Array(SIZE);
  for (let i = 0; i < SIZE; i += 1) table[i] = rng() * 2 - 1;
  return (x, channel = 0) => {
    const shifted = x + channel * 37.31;
    const i = Math.floor(shifted);
    const f = shifted - i;
    const a = table[((i % SIZE) + SIZE) % SIZE];
    const b = table[(((i + 1) % SIZE) + SIZE) % SIZE];
    const s = f * f * (3 - 2 * f);
    return a + (b - a) * s;
  };
}
