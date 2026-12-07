export type Rng = () => number;
export type EaseFn = (t: number) => number;
export type EaseName =
  | "linear"
  | "inQuad" | "outQuad" | "inOutQuad"
  | "inCubic" | "outCubic" | "inOutCubic"
  | "inQuart" | "outQuart" | "inOutQuart"
  | "inQuint" | "outQuint" | "inOutQuint"
  | "inSine" | "outSine" | "inOutSine"
  | "inExpo" | "outExpo" | "inOutExpo"
  | "inCirc" | "outCirc" | "inOutCirc"
  | "inBack" | "outBack" | "inOutBack"
  | "inElastic" | "outElastic" | "inOutElastic"
  | "inBounce" | "outBounce" | "inOutBounce";
export type Ease = EaseName | EaseFn;

export const easings: Readonly<Record<EaseName, EaseFn>>;
export function resolveEase(ease: Ease): EaseFn;
export function mulberry32(seed: number): Rng;
export function createNoise(rng: Rng): (x: number, channel?: number) => number;

export type TierId = 1 | 2 | 3;
export type TierName = "small" | "medium" | "large";
export type Channel = "ease" | "squash" | "sound" | "flash" | "particles" | "shake" | "pause" | "kick";

export interface Tier {
  name: TierName;
  channels: readonly Channel[];
  trauma: number;
  pauseMs: number;
  flashMs: number;
  squash: number;
  particles: number;
  kick: number;
}
export type TierTable = Readonly<Record<TierId, Tier>>;
export const TIERS: TierTable;
export const CHANNELS: readonly Channel[];
export function tierNumber(tier: unknown): TierId | undefined;

export interface Limits {
  maxPauseMs: number;
  flashesPerSec: number;
  reducedPulsesPerSec: number;
  traumaDecayPerSec: number;
  variationChance: number;
  maxTier3Share: number;
  playerAnticipationMaxMs: number;
  threatTelegraphMinMs: number;
}
export const LIMITS: Readonly<Limits>;

export interface ShakeConfig {
  exponent: 2 | 3;
  frequencyHz: number;
  maxAngleDeg: number;
  maxRollDeg: number;
  maxOffsetPx: number;
  kickMs: number;
}
export const SHAKE_DEFAULTS: Readonly<ShakeConfig>;
export const DEFAULTS: Readonly<{ squashMs: number; flashMs: number; pulseMs: number; rollMs: number }>;
export function shakeFromTrauma(trauma: number, exponent?: 2 | 3): number;

export interface EventDef {
  tier: TierId | TierName;
  /** Sound cue id. Required by the gate: the confirmation that survives reduce motion. */
  sound?: string;
  /** Particle emitter id handed to the cue listener. */
  particles?: string;
  particleCount?: number;
  text?: string;
  trauma?: number;
  pauseMs?: number;
  flashMs?: number;
  squash?: number;
  kick?: number;
  /** The most often the event can fire in one second. Required when the event adds trauma. */
  maxPerSec?: number;
  actor?: "player" | "threat";
  anticipationMs?: number;
  telegraphMs?: number;
  /** Set false to opt out of the one-in-three variation. */
  vary?: boolean;
  note?: string;
}
export type EventTable = Record<string, EventDef>;

export interface Vec2 { x: number; y: number }
export interface ScaleLike { x: number; y: number; z?: number }
export interface Squashable { scale: ScaleLike }
export interface FlashTarget {
  flash?: number;
  outline?: number;
  setFlash?(value: number): void;
  setOutline?(value: number): void;
  scale?: ScaleLike;
}

export interface FireContext {
  /** Object that takes the squash and the flash. */
  target?: FlashTarget & Partial<Squashable>;
  /** Where it happened; passed through to the cue as `position`. */
  at?: unknown;
  /** Direction of the action. The view kicks the opposite way on tier 3. */
  direction?: Vec2;
  value?: unknown;
}

export interface Cue {
  index: number;
  event: string;
  tier: TierId;
  tierName: TierName;
  /** Presentation time of the fire, in ms. */
  at: number;
  sound: string | null;
  particles: string | null;
  particleCount: number;
  text: string | null;
  /** True for the one fire in three that takes the harmless variation. */
  variant: boolean;
  /** Uniform in [-1, 1]; scale it into a pitch offset so repeats never sound identical. */
  detune: number;
  position: unknown;
  value: unknown;
  trauma: number;
  pauseMs: number;
  flashed: boolean;
  reduced: boolean;
}
export type CueListener = (cue: Cue, ctx: FireContext) => void;

export interface Clock { now(): number }

export interface JuiceOptions {
  /** The `fx` stream from window.__game.rng("fx"). Defaults to a fixed seed, never Math.random. */
  rng?: Rng;
  /** window.__game.clock. Used when update() is called without dt. */
  clock?: Clock;
  reduceMotion?: boolean;
  tiers?: TierTable;
  limits?: Partial<Limits>;
  shake?: Partial<ShakeConfig>;
  /** DESIGN.md motion tokens; shake_max_px sets shake.maxOffsetPx. */
  tokens?: { shake_max_px?: number; reduce_motion?: boolean };
  onCue?: CueListener;
}

export interface TweenOptions {
  from?: number;
  delay?: number;
  /** Run on simulation time, which a hit pause holds. Default: presentation time. */
  sim?: boolean;
  onDone?: () => void;
}
export interface TweenHandle {
  readonly done: boolean;
  readonly cancelled: boolean;
  cancel(): void;
  finish(): void;
}
export interface TimerHandle { cancel(): void }

export interface ActSpec {
  anticipationMs?: number;
  activeMs?: number;
  recoveryMs?: number;
  /** When input is accepted again. Default: the end of the active phase. */
  controlAtMs?: number;
  onStrike?: () => void;
  onControl?: () => void;
  onDone?: () => void;
}
export interface ActHandle {
  readonly phase: "anticipation" | "active" | "recovery" | "done";
  readonly control: boolean;
  readonly done: boolean;
  controlAtMs: number;
  totalMs: number;
  cancel(): void;
}

export interface JuiceState {
  t: number;
  simT: number;
  trauma: number;
  shake: number;
  pauseMs: number;
  timeScale: number;
  tweens: number;
  timers: number;
  fired: number;
  flashesDropped: number;
  reduceMotion: boolean;
}

export interface Juice {
  /** Advance by dt ms (or by the clock when omitted). Returns the simulation dt in ms after hit pause. */
  update(dtMs?: number): number;
  tween(obj: object, prop: string, to: number, ms: number, ease?: Ease, opts?: TweenOptions): TweenHandle;
  after(ms: number, fn: () => void, opts?: { sim?: boolean }): TimerHandle;
  addTrauma(amount: number): number;
  shake2d(): { x: number; y: number; angle: number };
  shake3d(): { pitch: number; yaw: number; roll: number };
  kick(x: number, y: number, amount?: number): void;
  hitPause(ms: number, scale?: number): number;
  squash(target: Squashable, amount: number, ms?: number,
    opts?: { axis?: "x" | "y" | "z"; ease?: Ease; delay?: number; sim?: boolean; onDone?: () => void }): TweenHandle;
  flash(target: FlashTarget, opts?: { ms?: number; pulseMs?: number }): boolean;
  roll(obj: object, prop: string, to: number, ms?: number,
    opts?: { from?: number; step?: number; ease?: Ease; delay?: number; format?: (n: number) => unknown; onDone?: () => void }): TweenHandle;
  act(spec?: ActSpec): ActHandle;
  defineEvents(table: EventTable): Readonly<Record<string, Readonly<EventDef>>>;
  fire(name: string, ctx?: FireContext): Cue;
  on(listener: CueListener): () => void;
  clear(): void;
  state(): JuiceState;
  setReduceMotion(value: boolean): void;
  readonly reduceMotion: boolean;
  readonly trauma: number;
  readonly shake: number;
  readonly timeScale: number;
  readonly time: number;
  readonly simTime: number;
  readonly rng: Rng;
  readonly events: Readonly<Record<string, Readonly<EventDef>>>;
  readonly log: readonly Cue[];
  readonly tiers: TierTable;
  readonly limits: Readonly<Limits>;
  readonly shakeConfig: Readonly<ShakeConfig>;
}

export function createJuice(options?: JuiceOptions): Juice;
export function defineEvents<T extends EventTable>(table: T, options?: { tiers?: TierTable; limits?: Partial<Limits> }): T;
export function prefersReducedMotion(): boolean;

export interface LintProblem { event: string; rule: string; structural: boolean; message: string }
export function lintEvents(events: unknown, options?: { tiers?: TierTable; limits?: Partial<Limits> }): LintProblem[];
