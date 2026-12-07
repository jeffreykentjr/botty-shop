import type { Cue, EventDef, Juice, ScaleLike, TweenHandle } from "./index.js";

export const RECIPE_EVENTS: Readonly<Record<"commit" | "consequence" | "flock-startle", Readonly<EventDef>>>;
export const RECIPE_DEFAULTS: Readonly<{
  commit: Readonly<{ heapMs: number; rollMs: number }>;
  consequence: Readonly<{ holdMs: number; moveMs: number; inkMs: number }>;
  flock: Readonly<{ waveSpeed: number; jitterMs: number; squash: number; squashMs: number }>;
}>;

export interface Point { x: number; y?: number; z?: number }

export interface CommitSpec {
  heap?: { scale?: ScaleLike; [key: string]: unknown };
  heapProp?: string;
  heapTo?: number;
  figure?: object;
  figureProp?: string;
  total?: number;
  format?: (n: number) => unknown;
  event?: string;
  at?: unknown;
  heapMs?: number;
  rollMs?: number;
}
export function commitResource(juice: Juice, spec: CommitSpec): { cue: Cue; totalMs: number; handles: TweenHandle[] };

export interface ConsequenceSpec {
  focus?: Point;
  to?: Point;
  mark?: object;
  markProp?: string;
  target?: object;
  event?: string;
  at?: unknown;
  holdMs?: number;
  moveMs?: number;
  inkMs?: number;
  onLand?: (cue: Cue) => void;
  onDone?: () => void;
}
export function landConsequence(juice: Juice, spec: ConsequenceSpec):
  { cue: Cue | null; landAtMs: number; totalMs: number; cut: boolean };

export interface FlockEntry { index: number; delayMs: number; variant: boolean }
export interface FlockSpec<M extends Point & { scale?: ScaleLike }> {
  members: M[];
  origin: Point;
  event?: string;
  /** World units per second. */
  waveSpeed?: number;
  jitterMs?: number;
  squash?: number;
  squashMs?: number;
  onReact?: (member: M, entry: FlockEntry) => void;
}
export function flockReact<M extends Point & { scale?: ScaleLike }>(juice: Juice, spec: FlockSpec<M>):
  { cue: Cue; schedule: FlockEntry[]; totalMs: number };
