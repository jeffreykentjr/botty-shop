#!/usr/bin/env node
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { flags, main, need, number } from "../lib/cli.mjs";
import { loadRoute, replayTrace, runRoute } from "../lib/route.mjs";
import { serveStatic } from "../lib/browser.mjs";

const USAGE = `gd-route --url URL --route route.json --out DIR [options]
gd-route --url URL --replay trace.json [--expect same|clean]

Drives a route through window.__game and records, per step: engine time, state key,
prompt, hotspot, idle gap, draw calls and programs. Saves record.json and trace.json.

  --url URL            page to drive
  --serve DIR          serve DIR on a free local port; --url is then a path such as /index.html
  --route FILE         { version: 1, seed, steps: [{ act }, { input }, { advance_ms }, { bot, count }, { checkpoint }] }
  --bot NAME           instead of --route: random, first or guided, for --steps actions (default 50)
  --out DIR            output directory
  --frames             fixed clock: screenshot before each action and step until the picture changes;
                       records feedback_ms and saves frames/NNN-before.png and NNN-after.png
  --profile            real clock: record frame intervals and attribute hitches to steps
  --worst-ms N         fail when any frame is longer than N ms (turns on --profile)
  --p95-ms N           fail when the 95th percentile frame is longer than N ms (turns on --profile)
  --first-minute       run the first-minute checks on the record (see gd-first-minute --help)
  --gap-ms N           engine time between actions (default 100)
  --max-idle-ms N      longest wait for a legal action before giving up (default 10000)
  --seed N             override the route's seed
  --viewport WxH       default 1280x800
  --replay FILE        replay a saved trace instead of running a route
  --expect MODE        with --replay: same (reproduces exactly, default) or clean (no invariant fires)
  --software-gl        WebGL on SwiftShader, the same pixels on any machine
Exit 0 on a clean route, 1 when an invariant fires, an action is refused unexpectedly, the page
logs an error or a budget is exceeded, 2 on a usage error.`;

main(async () => {
  const { values } = flags(USAGE, {
    url: { type: "string" }, serve: { type: "string" }, route: { type: "string" }, bot: { type: "string" }, steps: { type: "string" },
    out: { type: "string" }, frames: { type: "boolean" }, profile: { type: "boolean" }, "worst-ms": { type: "string" },
    "p95-ms": { type: "string" }, "first-minute": { type: "boolean" }, "gap-ms": { type: "string" }, "max-idle-ms": { type: "string" },
    seed: { type: "string" }, viewport: { type: "string" }, replay: { type: "string" }, expect: { type: "string" },
    "ready-ms": { type: "string" }, "browser-arg": { type: "string", multiple: true }, "software-gl": { type: "boolean" },
  });
  if (!values.url && !values.serve) need(values, USAGE, "url");
  const server = values.serve ? await serveStatic(values.serve) : null;
  const url = server ? new URL(values.url ?? "/", server.url).toString() : values.url;
  const viewport = values.viewport?.split("x").map(Number);
  const common = { url, viewport, readyMs: number(values["ready-ms"], "ready-ms", 15000), browserArgs: values["browser-arg"] ?? [], softwareGL: Boolean(values["software-gl"]) };
  try {
    if (values.replay) {
      const expect = values.expect ?? "same";
      if (!["same", "clean"].includes(expect)) throw new Error("--expect takes same or clean");
      const result = await replayTrace({ ...common, trace: readFileSync(values.replay, "utf8"), expect });
      for (const problem of result.problems) process.stdout.write(`FAIL ${problem}\n`);
      process.stdout.write(`replay ${result.ok ? "ok" : "failed"} (${expect}): ${result.violations.length} violation(s)\n`);
      return result.ok ? 0 : 1;
    }
    need(values, USAGE, "out");
    if (!values.route && !values.bot) need(values, USAGE, "route");
    const route = values.route ? loadRoute(values.route)
      : { version: 1, name: `bot-${values.bot}`, steps: [{ bot: values.bot, count: number(values.steps, "steps", 50) }] };
    const out = resolve(values.out);
    const { ok, record, problems } = await runRoute({
      ...common, route, out, frames: Boolean(values.frames),
      profile: Boolean(values.profile || values["worst-ms"] !== undefined || values["p95-ms"] !== undefined),
      worstMs: values["worst-ms"] === undefined ? undefined : number(values["worst-ms"], "worst-ms"),
      p95Ms: values["p95-ms"] === undefined ? undefined : number(values["p95-ms"], "p95-ms"),
      firstMinute: values["first-minute"] ? true : null,
      gapMs: values["gap-ms"] === undefined ? undefined : number(values["gap-ms"], "gap-ms"),
      maxIdleMs: number(values["max-idle-ms"], "max-idle-ms", 10000),
      seed: values.seed === undefined ? undefined : number(values.seed, "seed"),
    });
    for (const problem of problems) process.stdout.write(`FAIL ${problem}\n`);
    const stats = record.frame_stats;
    if (stats) process.stdout.write(`frames ${stats.frames}  median ${stats.median_ms} ms  p95 ${stats.p95_ms} ms  worst ${stats.worst_ms} ms  hitches ${stats.hitches.length}\n`);
    if (record.first_minute) process.stdout.write(`first minute ${JSON.stringify(record.first_minute.metrics)}\n`);
    process.stdout.write(`${record.steps.length} steps, end ${record.end.key} at ${record.end.at_ms} ms, ${ok ? "ok" : `${problems.length} problem(s)`} -> ${out}\n`);
    return ok ? 0 : 1;
  } finally {
    await server?.close();
  }
});
