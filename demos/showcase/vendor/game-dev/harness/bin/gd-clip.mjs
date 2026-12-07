#!/usr/bin/env node
import { resolve } from "node:path";
import { flags, main, need, number } from "../lib/cli.mjs";
import { clip, loadClip } from "../lib/clip.mjs";
import { serveStatic } from "../lib/browser.mjs";

const USAGE = `gd-clip --url URL --clip clip.json --out DIR [options]

Records a clip of the page under the fixed clock (?clock=fixed&seed=N): one PNG per frame,
1000/fps ms of engine time apart, with the clip's acts and inputs on their frames, encoded to
an mp4. Any engine works: Phaser, three.js or a plain canvas, as long as the page installs the
harness. WebGL runs on SwiftShader (GD_GPU=1 lets Chromium choose). The clip is made twice in
fresh pages and fails when a frame or the mp4 differs.

  --url URL            page to record (or --serve DIR to serve a built game)
  --serve DIR          serve DIR on a free local port; --url is then a path such as /index.html
  --clip FILE          clip.json: { version: 1, name, seed, fps, seconds, viewport, query, stills, at: [{ frame, act | input }] }
  --out DIR            NAME.mp4, NAME-fNNNN.png stills and NAME.json (frame hashes, end state) go here
  --repeat N           runs; 2 or more checks determinism (default 2)
  --no-mp4             frames and hashes only
  --ready-ms N         time allowed for window.__game.ready (default 15000)
  --browser-arg ARG    extra Chromium flag; repeatable
Exit 0 when the clip is repeatable and nothing failed, 1 on a failure, 2 on a usage error.`;

main(async () => {
  const { values } = flags(USAGE, {
    url: { type: "string" }, serve: { type: "string" }, clip: { type: "string" }, out: { type: "string" },
    repeat: { type: "string" }, "no-mp4": { type: "boolean" }, "ready-ms": { type: "string" },
    "browser-arg": { type: "string", multiple: true },
  });
  need(values, USAGE, "clip", "out");
  if (!values.url && !values.serve) need(values, USAGE, "url");
  const spec = loadClip(values.clip);
  const server = values.serve ? await serveStatic(values.serve) : null;
  try {
    const result = await clip({
      url: server ? new URL(values.url ?? "/", server.url).toString() : values.url, spec, out: resolve(values.out),
      repeat: number(values.repeat, "repeat", 2), mp4: !values["no-mp4"], readyMs: number(values["ready-ms"], "ready-ms", 15000),
      browserArgs: values["browser-arg"] ?? [], log: (line) => process.stdout.write(`${line}\n`),
    });
    for (const problem of result.problems) process.stdout.write(`FAIL ${problem}\n`);
    process.stdout.write(`${result.ok ? "ok" : "FAIL"} ${result.name}: ${result.frames} frames, ${result.repeat} runs${result.mp4 ? `, ${result.mp4} sha256 ${result.sha256.slice(0, 12)}` : ""} -> ${result.out}\n`);
    return result.ok ? 0 : 1;
  } finally {
    await server?.close();
  }
});
