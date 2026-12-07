// Types for the gd harness. Field names follow capabilities/CONTRACTS.md section (b).

export type Action = { type: string; [parameter: string]: unknown };

/**
 * A legalActions() entry for a continuous action: fixed fields as they are, and each free
 * number with an inclusive [min, max]. { type: "walk", $range: { x: [0, 1280], y: [420, 800] } }
 */
export type ActionTemplate = { type: string; $range: Record<string, [number, number]>; [fixed: string]: unknown };
export type LegalEntry = Action | ActionTemplate;

/** Counted at the WebGL calls, for any engine. */
export interface RenderStats {
  /** Frames that drew or cleared since install: repaints. */
  frames: number;
  /** The last frame's draw calls and triangles. */
  draw_calls: number;
  triangles: number;
  /** Programs alive now. */
  programs: number;
  total_draw_calls: number;
  /** Clock time of the last repaint, or null. */
  last_frame_ms: number | null;
}

export interface Invariant {
  id: string;
  /** true when the invariant holds, otherwise the message to record. */
  check(): true | string;
}

export type TraceEvent =
  | { i: number; at_ms: number; kind: "checkpoint"; key: string; label?: string }
  | { i: number; at_ms: number; kind: "action"; action: Action; result: "accepted" | "refused"; reason?: string; key: string }
  | { i: number; at_ms: number; kind: "violation"; id: string; message: string };

export interface UiRow {
  id: string;
  /** [x, y, width, height] in CSS pixels. */
  rect: [number, number, number, number];
  /** Accessible name: aria-label, else the text. */
  name?: string;
  opaque: boolean;
  diegetic: "diegetic" | "non-diegetic" | "spatial" | "meta" | string;
  text?: string;
  font_px?: number;
  font_weight?: number;
  color?: [number, number, number];
  /** null when no opaque CSS background sits behind the text; the contrast grader measures the capture. */
  background?: [number, number, number] | null;
  clipped?: boolean;
  overflow?: boolean;
  parent?: string;
  /** Action type this control triggers (data-action). */
  action?: string;
  highlight?: boolean;
  allow_overlap?: boolean;
}

export interface SceneReport {
  version: 1;
  viewport: [number, number];
  text_scale: number;
  draw_calls: number;
  triangles: number;
  programs: number;
  materials: Array<{ id: string; factory: boolean; meshes: number }>;
  entities: Array<Record<string, unknown>>;
  ui: UiRow[];
  /** Accessible names of the [data-ui] elements the accessibility tree exposes, painted or not. */
  ax: string[];
  [extra: string]: unknown;
}

/** What the game is asking the player to do now. */
export interface Guidance {
  /** The prompt text on screen. */
  prompt: string;
  /** id of the highlighted UI row, or null. */
  hotspot: string | null;
  /** The action the prompt asks for, or null when the player is free to choose. */
  expects: Action | null;
}

export interface Clock {
  readonly mode: "real" | "fixed";
  readonly stepMs: number;
  /** Engine milliseconds. */
  now(): number;
  /** Fixed mode only: run fixed steps covering ms, then render one frame and run the invariants. Returns the step count. */
  advance(ms: number): number;
  /** Real mode: start the fixed-step loop (frame time clamped at 250 ms). Fixed mode: no-op. */
  start(): void;
  stop(): void;
  reset(): void;
  resume(): void;
  uninstall(): void;
  readonly tick: number;
  readonly frames: number;
  readonly stopped: boolean;
  /** Fixed mode: true until ready resolves; timers run on the wall clock while it is. */
  readonly loading: boolean;
  loaded(): void;
  /** The unpatched timing functions, for loaders that must wait on the wall clock. */
  readonly real: {
    now(): number;
    Date: DateConstructor;
    requestAnimationFrame?: typeof requestAnimationFrame;
    cancelAnimationFrame?: typeof cancelAnimationFrame;
    setTimeout?: typeof setTimeout;
    clearTimeout?: typeof clearTimeout;
    setInterval?: typeof setInterval;
    clearInterval?: typeof clearInterval;
  };
}

export interface RngStreams {
  (stream: string): () => number;
  reset(seed?: number): void;
  names(): string[];
}

export interface ReplayResult {
  ok: boolean;
  firstDivergence?: number;
  violations: Array<{ i: number; id: string; message: string }>;
}

export interface Trace {
  events: TraceEvent[];
  checkpoint(label?: string): TraceEvent;
  /** JSON: { version, build, seed, level, events } */
  export(): string;
  replay(json: string | object): Promise<ReplayResult>;
}

export interface GameAdapter {
  /** JSON-serializable projection of authoritative state. Include key, or supply key(). */
  state(): Record<string, unknown>;
  key?(): string;
  /** Same set and order as rules.actions(state). A continuous action is one $range template. */
  legalActions(): LegalEntry[];
  /** Refines $range template matches (walkable ground with a pond in it). Not asked for discrete entries. */
  isLegal?(action: Action): boolean;
  /**
   * The real input handler. Return false or { ok: false, reason }, or throw RangeError, to refuse.
   * A game whose rules answer later (a worker) returns a promise of the same; the harness queues acts.
   */
  act(action: Action): boolean | void | { ok: boolean; reason?: string } | Promise<boolean | void | { ok: boolean; reason?: string }>;
  /** One fixed simulation step. */
  step?(dtMs: number): void;
  /** Draw one frame. alpha is the interpolation fraction in real mode and 1 in fixed mode. */
  render?(alpha: number): void;
  /** Return to the initial state for a seed and level. Needed by trace.replay. */
  reset?(seed: number, level: string | null): void | Promise<unknown>;
  invariants?: Invariant[];
  sceneReport?(): Partial<SceneReport>;
  guidance?(): Guidance | null;
  tension?(): number;
  ready?: Promise<unknown>;
  /** Render on demand: true when there is nothing to draw until the next input or reply. */
  idle?(): boolean;
  /** Render on demand: draw now. Called after every act and on harness.invalidate(). */
  wake?(reason: string): void;
  /** A three.js renderer; draw calls, triangles and programs are read from renderer.info. */
  renderer?: { info: unknown };
  build?: string;
  level?: string;
  stepMs?: number;
}

export interface HarnessOptions {
  /** uint32. Default: ?seed= from the URL, else 1. */
  seed?: number;
  /** Default: ?clock= from the URL, else "real". */
  clock?: "real" | "fixed";
  stepMs?: number;
  /** Root font-size multiplier. Default: ?text= from the URL, else 1. */
  textScale?: number;
  /** Replace Math.random with the "math" stream. */
  seedMathRandom?: boolean;
  /** Violation when act() accepts an action outside legalActions() or refuses one inside it. Default true. */
  checkLegality?: boolean;
  /** Which globals the fixed clock replaces. All true by default. */
  patch?: { performance?: boolean; date?: boolean; raf?: boolean; timers?: boolean };
  build?: string;
  level?: string;
  renderer?: { info: unknown };
  /** The global to install on. Default globalThis. */
  target?: object;
  /** Query string to read instead of location.search. */
  search?: string;
  /** Set target.__game. Default true. */
  expose?: boolean;
  /** Function names whose unseeded draws are excused (default ["generateUUID"]). */
  allowRandom?: string[];
  /** Stack-frame patterns for libraries calling themselves (default three.js and Phaser). */
  allowLibraries?: RegExp[];
  /** Count WebGL draw calls for sceneReport and renderStats. Default true. */
  countDraws?: boolean;
  onViolation?(failure: { id: string; message: string; i: number; at_ms: number; trace: string }): void;
}

export interface GameHarness {
  /** The session seed; trace.replay switches it to the trace's seed. */
  readonly seed: number;
  clock: Clock;
  rng: RngStreams;
  textScale: number;
  state(): Record<string, unknown> & { key?: string };
  legalActions(): LegalEntry[];
  /** Is this action legal now: listed exactly, or inside a $range template and the game's isLegal. */
  isLegal(action: Action): boolean;
  /** A promise when the game's act answers later. */
  act(action: Action): { ok: boolean; reason?: string; key: string } | Promise<{ ok: boolean; reason?: string; key: string }>;
  invariants: Invariant[];
  trace: Trace;
  sceneReport(): SceneReport;
  ready: Promise<void>;
  guidance(): Guidance | null;
  tension(): number | null;
  /** true: nothing to draw; false: drawing, or a reply is due; null: the game does not say. */
  idle(): boolean | null;
  /** Wait for queued acts, then until idle() is not false (fixed clock: one step at a time). */
  settled(options?: { maxMs?: number }): Promise<{ idle: boolean | null; waited_ms: number; at_ms: number; frames: number | null }>;
  /** Ask the game to draw: something outside an act changed the picture. */
  invalidate(reason?: string): void;
  /** null when the page has no WebGL. */
  renderStats(): RenderStats | null;
  /** Acts queued or awaiting their reply. */
  readonly pending: number;
  readonly halted: { id: string; message: string; i: number; at_ms: number } | null;
  readonly level: string | null;
  build: string;
}

export function installHarness(game: GameAdapter, options?: HarnessOptions): GameHarness;
export default installHarness;

export const invariant: {
  noDeadEnd(game: Pick<GameAdapter, "legalActions">, over: () => boolean): Invariant;
  finiteState(game: Pick<GameAdapter, "state">): Invariant;
  nonNegative(game: Pick<GameAdapter, "state">, field: string): Invariant;
};

export function createClock(options?: {
  mode?: "real" | "fixed";
  stepMs?: number;
  step?(dtMs: number): void;
  render?(alpha: number): void;
  afterAdvance?(): void;
  /** Runs after each frame the clock runs. */
  afterFrame?(): void;
  target?: object;
  patch?: HarnessOptions["patch"];
  /** Fixed mode: timers stay on the wall clock until loaded() is called. */
  loading?: boolean;
}): Clock;
export function createStreams(seed: number): RngStreams;
export function mulberry32(seed: number): () => number;
export function streamSeed(seed: number, stream: string): number;
export function collectUi(root?: Document, selector?: string): UiRow[];
/** Accessible names of the elements matching selector that the accessibility tree exposes, in document order. */
export function collectAx(root?: Document, selector?: string): string[];
export function parseColor(text: string): [number, number, number, number] | null;

export const RANGE: "$range";
export function isContinuous(entry: LegalEntry): entry is ActionTemplate;
export function matchesLegal(entry: LegalEntry, action: Action): boolean;
export function isLegalAction(list: LegalEntry[], action: Action, refine?: (action: Action) => boolean): boolean;
/** A discrete entry as it is; a template at a point drawn from random, rounded to 0.001. */
export function sampleLegal(entry: LegalEntry, random: () => number): Action;
/** A template counts as two choices on its own. */
export function choiceCount(list: LegalEntry[]): number;
/** Patch the WebGL prototypes on target once; returns the shared counters. */
export function instrumentWebGL(target?: object, options?: { now?: () => number }): RenderStats & { endFrame(): void; snapshot(): RenderStats };

export const STEP_MS: number;
export const MAX_FRAME_MS: number;
export const TRACE_VERSION: 1;
export const SCENE_REPORT_VERSION: 1;

declare global {
  interface Window {
    __game?: GameHarness;
    __gameFailure?: { id: string; message: string; i: number; at_ms: number; trace: string };
  }
}
