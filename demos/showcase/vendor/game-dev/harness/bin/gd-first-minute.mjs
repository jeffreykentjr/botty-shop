#!/usr/bin/env node
import { readFileSync } from "node:fs";
import { flags, main, need, number } from "../lib/cli.mjs";
import { DEFAULTS, firstMinute } from "../lib/firstminute.mjs";

const USAGE = `gd-first-minute --record DIR/record.json [options]

Checks a gd-route record (made with --frames) against the first-minute limits.

  --first-input-ms N     time to the first accepted input (default ${DEFAULTS.first_input_ms})
  --words N              words on screen before the first action (default ${DEFAULTS.words})
  --feedback-ms N        action to visible change (default ${DEFAULTS.feedback_ms})
  --first-decision-ms N  time to the first unprompted choice between two or more actions (default ${DEFAULTS.first_decision_ms})
  --idle-ms N            longest gap with no input accepted (default ${DEFAULTS.idle_ms})
  --json                 print metrics, thresholds and problems as JSON
The prompt, the highlighted control and the expected action must agree after every step.
Exit 0 when every check passes, 1 otherwise, 2 on a usage error.`;

main(async () => {
  const { values } = flags(USAGE, {
    record: { type: "string" }, "first-input-ms": { type: "string" }, words: { type: "string" }, "feedback-ms": { type: "string" },
    "first-decision-ms": { type: "string" }, "idle-ms": { type: "string" }, json: { type: "boolean" },
  });
  need(values, USAGE, "record");
  const thresholds = {};
  for (const [flag, key] of [["first-input-ms", "first_input_ms"], ["words", "words"], ["feedback-ms", "feedback_ms"],
    ["first-decision-ms", "first_decision_ms"], ["idle-ms", "idle_ms"]]) {
    if (values[flag] !== undefined) thresholds[key] = number(values[flag], flag);
  }
  const result = firstMinute(JSON.parse(readFileSync(values.record, "utf8")), thresholds);
  if (values.json) process.stdout.write(`${JSON.stringify(result, null, 1)}\n`);
  else {
    for (const [name, value] of Object.entries(result.metrics)) process.stdout.write(`${name}: ${value}\n`);
    for (const problem of result.problems) process.stdout.write(`FAIL ${problem}\n`);
    process.stdout.write(result.ok ? "first minute ok\n" : `first minute: ${result.problems.length} problem(s)\n`);
  }
  return result.ok ? 0 : 1;
});
