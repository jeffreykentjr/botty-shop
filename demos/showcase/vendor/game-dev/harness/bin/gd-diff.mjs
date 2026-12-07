#!/usr/bin/env node
import { flags, main, need, number } from "../lib/cli.mjs";
import { diffDirs } from "../lib/diff.mjs";

const USAGE = `gd-diff --baseline DIR --candidate DIR [options]

Per-pixel comparison of two capture sets, matched by file name.

  --tolerance N        per-channel difference (0-255) a pixel may have and still match (default 0)
  --max-fraction F     fraction of pixels per shot allowed to differ (default 0)
  --out DIR            write a picture of the changed pixels for each failing shot
  --json               print the full result as JSON
Exit 0 when every shot matches, 1 when any shot differs, is missing or changed size, 2 on a usage error.`;

main(async () => {
  const { values } = flags(USAGE, {
    baseline: { type: "string" }, candidate: { type: "string" }, tolerance: { type: "string" },
    "max-fraction": { type: "string" }, out: { type: "string" }, json: { type: "boolean" },
  });
  need(values, USAGE, "baseline", "candidate");
  const result = diffDirs(values.baseline, values.candidate, {
    tolerance: number(values.tolerance, "tolerance", 0), maxFraction: number(values["max-fraction"], "max-fraction", 0), out: values.out ?? null,
  });
  if (values.json) process.stdout.write(`${JSON.stringify(result, null, 1)}\n`);
  else {
    for (const shot of result.shots) process.stdout.write(`${shot.ok ? "same" : "DIFF"} ${shot.name}${shot.ok ? "" : `  ${shot.problem}`}\n`);
    if (!result.compared) process.stdout.write("no PNG files to compare\n");
    process.stdout.write(`${result.compared} shots compared, ${result.failed} differ\n`);
  }
  return result.ok ? 0 : 1;
});
