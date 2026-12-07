#!/usr/bin/env node
import { writeFileSync } from "node:fs";
import { flags, main, need, number } from "../lib/cli.mjs";
import { assemble } from "../lib/telemetry.mjs";

const USAGE = `gd-telemetry --out telemetry.json [--runs runs.jsonl]... [--route DIR]... [--shots DIR]... [--measurements FILE]...

Assembles the telemetry file the critic's verify_claims.py reads (CONTRACTS.md section g).

  --runs FILE          run rows from a bot sweep (JSON array or JSON Lines); timeline and resources become
                       duration_s, stuck_intervals, time_to_first_success_s and resource_curves
  --route DIR          a gd-route output directory (or its record.json); adds one browser-driven run,
                       and min_fps when the route was profiled
  --shots DIR          a gd-capture output directory; adds one shot row per capture with its UI rectangles,
                       the accessibility names and the names painted inside the viewport
  --measurements FILE  a JSON list of { subject, shot, metric, value, reference, tolerance } rows
  --build ID           build identifier to record
  --stuck-ms N         gap that counts as a stuck interval (default 5000)
  --out FILE           where to write the file
Exit 0 when the file is written, 2 on a usage error or an unreadable input.`;

main(async () => {
  const many = { type: "string", multiple: true };
  const { values } = flags(USAGE, { runs: many, route: many, shots: many, measurements: many, build: { type: "string" },
    "stuck-ms": { type: "string" }, out: { type: "string" } });
  need(values, USAGE, "out");
  const telemetry = assemble({ runs: values.runs, routes: values.route, shots: values.shots, measurements: values.measurements,
    build: values.build ?? null, stuckMs: number(values["stuck-ms"], "stuck-ms", 5000) });
  writeFileSync(values.out, `${JSON.stringify(telemetry, null, 1)}\n`);
  process.stdout.write(`${telemetry.runs.length} runs, ${telemetry.shots.length} shots, ${telemetry.measurements.length} measurements -> ${values.out}\n`);
  return 0;
});
