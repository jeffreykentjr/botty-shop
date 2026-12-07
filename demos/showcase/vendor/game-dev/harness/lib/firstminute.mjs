// First-minute checks over a gd-route record: how long before the game accepts an
// input, how much there is to read first, how fast an action answers, how soon a real
// decision arrives, whether the prompt, the highlighted control and the legal action
// agree after every step, and the longest wait.

import { isLegalAction } from "../src/legal.mjs";

export const DEFAULTS = {
  first_input_ms: 30000,      // (default) time to the first accepted input
  words: 40,                  // (default) words on screen before the first action
  feedback_ms: 100,           // (default) action to visible change
  first_decision_ms: 90000,   // (default) time to the first unprompted choice between 2+ actions
  idle_ms: 5000,              // (default) longest wait with no input accepted
};

export const words = (text) => String(text ?? "").trim().split(/\s+/).filter(Boolean).length;
const fold = (text) => String(text ?? "").toLowerCase().replace(/\s+/g, " ").trim();

/** Words a player can read: every UI text row, plus the prompt when no row shows it. */
export function wordsOnScreen(snapshot) {
  const rows = (snapshot.ui ?? []).filter((row) => row.text);
  // A row whose text repeats inside its parent's text is counted once.
  let total = 0;
  for (const row of rows) {
    const parent = rows.find((other) => other.id === row.parent);
    if (!parent || !fold(parent.text).includes(fold(row.text))) total += words(row.text);
  }
  const prompt = snapshot.guidance?.prompt;
  if (prompt && !rows.some((row) => fold(row.text).includes(fold(prompt)))) total += words(prompt);
  return total;
}

/**
 * Prompt, hotspot and action agreement for one snapshot
 * ({ guidance, legal, ui }). Returns a list of problems; empty means they agree.
 */
export function agreement(snapshot) {
  const guide = snapshot.guidance;
  if (!guide) return [];
  const problems = [];
  const ui = snapshot.ui ?? [];
  const legal = snapshot.legal ?? [];
  const prompt = fold(guide.prompt);
  if (!prompt) problems.push("guidance has no prompt text");
  else if (!ui.some((row) => fold(row.text).includes(prompt))) problems.push(`prompt "${guide.prompt}" is not on screen`);
  const expects = guide.expects ?? null;
  if (expects && !isLegalAction(legal, expects)) {
    problems.push(`prompt asks for ${JSON.stringify(expects)}, which is not a legal action (stale prompt)`);
  }
  if (guide.hotspot) {
    const spot = ui.find((row) => row.id === guide.hotspot);
    if (!spot) problems.push(`hotspot ${guide.hotspot} is not on screen`);
    else {
      if (!spot.highlight) problems.push(`hotspot ${guide.hotspot} is not highlighted`);
      if (expects && spot.action && spot.action !== expects.type) {
        problems.push(`hotspot ${guide.hotspot} triggers ${spot.action}, the prompt asks for ${expects.type}`);
      }
      if (spot.text && prompt && !prompt.includes(fold(spot.text))) {
        problems.push(`prompt "${guide.prompt}" does not name the highlighted control "${spot.text}"`);
      }
    }
    for (const row of ui) {
      if (row.highlight && row.id !== guide.hotspot) problems.push(`${row.id} is highlighted and the hotspot is ${guide.hotspot}`);
    }
  } else if (expects) {
    problems.push(`prompt asks for ${expects.type} and no hotspot is highlighted`);
  }
  return problems;
}

/**
 * @param {object} record     a gd-route record.json
 * @param {object} thresholds overrides for DEFAULTS
 * @returns {{ ok: boolean, metrics: object, thresholds: object, problems: string[] }}
 */
export function firstMinute(record, thresholds = {}) {
  const limit = { ...DEFAULTS, ...thresholds };
  const steps = record.steps ?? [];
  const actions = steps.filter((step) => step.kind === "act" || step.kind === "input");
  const accepted = actions.filter((step) => step.ok);
  const first = accepted[0];
  const decision = accepted.find((step) => step.legal_before >= 2 && !step.guided);
  const measured = accepted.filter((step) => step.feedback_ms !== undefined);
  const slow = measured.filter((step) => step.feedback_ms === null || step.feedback_ms > limit.feedback_ms);
  const worstFeedback = measured.length
    ? (measured.some((step) => step.feedback_ms === null) ? null : Math.max(...measured.map((step) => step.feedback_ms)))
    : undefined;
  const disagreements = [];
  for (const problem of record.start?.agreement ?? []) disagreements.push({ step: "start", problem });
  for (const step of steps) for (const problem of step.agreement ?? []) disagreements.push({ step: step.i, problem });

  const metrics = {
    time_to_first_input_ms: first ? first.at_ms : null,
    words_before_first_action: record.start?.words ?? null,
    feedback_ms_worst: worstFeedback === undefined ? "not measured" : worstFeedback,
    feedback_steps_measured: measured.length,
    time_to_first_decision_ms: decision ? decision.at_ms : null,
    agreement_problems: disagreements.length,
    longest_idle_ms: steps.reduce((most, step) => Math.max(most, step.idle_ms ?? 0), 0),
    steps: actions.length,
  };

  const problems = [];
  if (!first) problems.push("no input was accepted");
  else if (first.at_ms > limit.first_input_ms) problems.push(`first input accepted at ${first.at_ms} ms, limit ${limit.first_input_ms} ms`);
  if (metrics.words_before_first_action === null) problems.push("the record has no start snapshot");
  else if (metrics.words_before_first_action > limit.words) {
    problems.push(`${metrics.words_before_first_action} words on screen before the first action, limit ${limit.words}`);
  }
  if (!measured.length) problems.push("feedback latency was not measured (run gd-route with --frames)");
  for (const step of slow) {
    problems.push(step.feedback_ms === null
      ? `step ${step.i} ${JSON.stringify(step.action)}: no visible change within ${step.feedback_window_ms} ms`
      : `step ${step.i} ${JSON.stringify(step.action)}: feedback after ${step.feedback_ms} ms, limit ${limit.feedback_ms} ms`);
  }
  if (!decision) problems.push("no unprompted choice between two or more actions was reached");
  else if (decision.at_ms > limit.first_decision_ms) {
    problems.push(`first decision at ${decision.at_ms} ms, limit ${limit.first_decision_ms} ms`);
  }
  for (const item of disagreements) problems.push(`step ${item.step}: ${item.problem}`);
  if (metrics.longest_idle_ms > limit.idle_ms) problems.push(`longest idle gap ${metrics.longest_idle_ms} ms, limit ${limit.idle_ms} ms`);
  return { ok: problems.length === 0, metrics, thresholds: limit, problems };
}
