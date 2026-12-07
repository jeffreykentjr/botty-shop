import type { EventDef, Limits, LintProblem, TierTable } from "./index.js";

export const EVENT_KEYS: readonly string[];
export function lintEvents(events: unknown, options?: { tiers?: TierTable; limits?: Partial<Limits> }): LintProblem[];
export function formatProblems(problems: LintProblem[]): string[];
export function effective(def: EventDef, tiers?: TierTable): {
  trauma: number; pauseMs: number; flashMs: number; squash: number; kick: number; particleCount: number;
};
