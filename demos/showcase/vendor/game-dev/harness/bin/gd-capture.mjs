#!/usr/bin/env node
import { resolve } from "node:path";
import { flags, grade, main, need, number } from "../lib/cli.mjs";
import { capture, loadShots, TEXT_SCALES, VIEWPORTS } from "../lib/capture.mjs";
import { serveStatic } from "../lib/browser.mjs";

const USAGE = `gd-capture --url URL --shots shots.json --out DIR [options]

Captures every shot in an isolated page under the fixed clock (?clock=fixed&seed=N),
at each viewport and text scale, twice, and fails when the two captures differ.

  --url URL            page to capture (or --serve DIR to serve a built game)
  --serve DIR          serve DIR on a free local port; --url is then a path such as /index.html
  --shots FILE         shots.json: { version: 1, seed, viewports, text_scales, shots: [{ id, query, steps, advance_ms }] }
  --out DIR            PNG, sidecar JSON and manifest.json go here; second captures go to DIR/repeat
  --viewports LIST     e.g. 1280x800,390x844 (default ${VIEWPORTS.map((v) => v.join("x")).join(",")})
  --text-scales LIST   e.g. 1,2 (default ${TEXT_SCALES.join(",")})
  --repeat N           captures per shot; 2 or more checks determinism (default 2)
  --seed N             override the seed in shots.json
  --grade LIST         run graders on DIR afterwards: overlap (or ui-overlap), contrast, luma, chroma
  --spec FILE          grade.json with the luma and chroma expectations; luma without it only reports
  --ready-ms N         time allowed for window.__game.ready (default 15000)
  --browser-arg ARG    extra Chromium flag; repeatable
  --software-gl        WebGL on SwiftShader, the same pixels on any machine (gd-clip's default)
Exit 0 when every capture and grader passes, 1 on a failure, 2 on a usage error.`;

main(async () => {
  const { values } = flags(USAGE, {
    url: { type: "string" }, serve: { type: "string" }, shots: { type: "string" }, out: { type: "string" },
    viewports: { type: "string" }, "text-scales": { type: "string" }, repeat: { type: "string" }, seed: { type: "string" },
    grade: { type: "string" }, spec: { type: "string" }, "ready-ms": { type: "string" },
    "browser-arg": { type: "string", multiple: true }, "software-gl": { type: "boolean" },
  });
  need(values, USAGE, "shots", "out");
  if (!values.url && !values.serve) need(values, USAGE, "url");
  const spec = loadShots(values.shots);
  const viewports = values.viewports?.split(",").map((item) => item.split("x").map(Number));
  if (viewports?.some((v) => v.length !== 2 || v.some((n) => !(n > 0)))) throw new Error("--viewports needs WIDTHxHEIGHT entries");
  const textScales = values["text-scales"]?.split(",").map(Number);
  const server = values.serve ? await serveStatic(values.serve) : null;
  const out = resolve(values.out);
  let ok;
  try {
    const result = await capture({
      url: server ? new URL(values.url ?? "/", server.url).toString() : values.url, spec, out, viewports, textScales,
      repeat: number(values.repeat, "repeat", 2), seed: values.seed === undefined ? undefined : number(values.seed, "seed"),
      readyMs: number(values["ready-ms"], "ready-ms", 15000), browserArgs: values["browser-arg"] ?? [], softwareGL: Boolean(values["software-gl"]),
      log: (line) => process.stdout.write(`${line}\n`),
    });
    ok = result.ok;
    process.stdout.write(`${result.captures.length} captures, ${result.captures.filter((c) => !c.ok).length} failed -> ${out}\n`);
  } finally {
    await server?.close();
  }
  for (const name of (values.grade ?? "").split(",").map((item) => item.trim()).filter(Boolean)) {
    const grader = name === "ui-overlap" ? "overlap" : name;
    const args = [grader, out];
    if (grader === "chroma" && !values.spec) throw new Error("--grade chroma needs --spec grade.json");
    if ((grader === "luma" || grader === "chroma") && values.spec) args.push("--spec", values.spec);
    const result = grade(args);
    process.stdout.write(result.stdout);
    process.stderr.write(result.stderr);
    ok = ok && result.ok;
  }
  return ok ? 0 : 1;
});
