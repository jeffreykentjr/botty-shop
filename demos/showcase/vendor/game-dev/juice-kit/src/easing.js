// Easing curves. Each maps t in [0, 1] to a progress value with f(0) = 0 and f(1) = 1.
// Back and elastic leave [0, 1] on the way; that overshoot is the point.

const { PI, sin, cos, sqrt, pow } = Math;
const BACK = 1.70158;
const BACK_IN_OUT = BACK * 1.525;
const ELASTIC = (2 * PI) / 3;
const ELASTIC_IN_OUT = (2 * PI) / 4.5;

function outBounce(t) {
  const n = 7.5625, d = 2.75;
  if (t < 1 / d) return n * t * t;
  if (t < 2 / d) return n * (t -= 1.5 / d) * t + 0.75;
  if (t < 2.5 / d) return n * (t -= 2.25 / d) * t + 0.9375;
  return n * (t -= 2.625 / d) * t + 0.984375;
}

const power = (p) => ({
  in: (t) => pow(t, p),
  out: (t) => 1 - pow(1 - t, p),
  inOut: (t) => (t < 0.5 ? pow(2 * t, p) / 2 : 1 - pow(2 - 2 * t, p) / 2),
});
const quad = power(2), cubic = power(3), quart = power(4), quint = power(5);

export const easings = Object.freeze({
  linear: (t) => t,
  inQuad: quad.in, outQuad: quad.out, inOutQuad: quad.inOut,
  inCubic: cubic.in, outCubic: cubic.out, inOutCubic: cubic.inOut,
  inQuart: quart.in, outQuart: quart.out, inOutQuart: quart.inOut,
  inQuint: quint.in, outQuint: quint.out, inOutQuint: quint.inOut,
  inSine: (t) => 1 - cos((t * PI) / 2),
  outSine: (t) => sin((t * PI) / 2),
  inOutSine: (t) => -(cos(PI * t) - 1) / 2,
  inExpo: (t) => (t === 0 ? 0 : pow(2, 10 * t - 10)),
  outExpo: (t) => (t === 1 ? 1 : 1 - pow(2, -10 * t)),
  inOutExpo: (t) => (t === 0 ? 0 : t === 1 ? 1 : t < 0.5 ? pow(2, 20 * t - 10) / 2 : (2 - pow(2, -20 * t + 10)) / 2),
  inCirc: (t) => 1 - sqrt(1 - t * t),
  outCirc: (t) => sqrt(1 - (t - 1) * (t - 1)),
  inOutCirc: (t) => (t < 0.5 ? (1 - sqrt(1 - 4 * t * t)) / 2 : (sqrt(1 - pow(-2 * t + 2, 2)) + 1) / 2),
  inBack: (t) => (BACK + 1) * t * t * t - BACK * t * t,
  outBack: (t) => 1 + (BACK + 1) * pow(t - 1, 3) + BACK * pow(t - 1, 2),
  inOutBack: (t) => (t < 0.5
    ? (pow(2 * t, 2) * ((BACK_IN_OUT + 1) * 2 * t - BACK_IN_OUT)) / 2
    : (pow(2 * t - 2, 2) * ((BACK_IN_OUT + 1) * (2 * t - 2) + BACK_IN_OUT) + 2) / 2),
  inElastic: (t) => (t === 0 ? 0 : t === 1 ? 1 : -pow(2, 10 * t - 10) * sin((10 * t - 10.75) * ELASTIC)),
  outElastic: (t) => (t === 0 ? 0 : t === 1 ? 1 : pow(2, -10 * t) * sin((10 * t - 0.75) * ELASTIC) + 1),
  inOutElastic: (t) => (t === 0 ? 0 : t === 1 ? 1 : t < 0.5
    ? -(pow(2, 20 * t - 10) * sin((20 * t - 11.125) * ELASTIC_IN_OUT)) / 2
    : (pow(2, -20 * t + 10) * sin((20 * t - 11.125) * ELASTIC_IN_OUT)) / 2 + 1),
  inBounce: (t) => 1 - outBounce(1 - t),
  outBounce,
  inOutBounce: (t) => (t < 0.5 ? (1 - outBounce(1 - 2 * t)) / 2 : (1 + outBounce(2 * t - 1)) / 2),
});

/** Resolve an easing name or function. Unknown names throw, so a typo never falls back to linear. */
export function resolveEase(ease) {
  if (typeof ease === "function") return ease;
  const found = easings[ease];
  if (!found) throw new RangeError(`juice-kit: unknown easing "${ease}"`);
  return found;
}
