#!/usr/bin/env node
// Gate: lint one or more event tables. Exit 0 when every table passes, 1 when any fails, 2 on a usage error.
//   node bin/juice-gate.mjs src/feel/events.json
//   node bin/juice-gate.mjs src/feel/events.js          (export `events` or a default export)
//   node bin/juice-gate.mjs --expect-fail fixtures/negative/*.json   (exit 0 only when every table fails)

import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { formatProblems, lintEvents } from "../src/lint.js";

async function load(file) {
  const path = resolve(file);
  if (path.endsWith(".json")) {
    const data = JSON.parse(await readFile(path, "utf8"));
    return data.events ?? data;
  }
  const module = await import(pathToFileURL(path).href);
  const table = module.events ?? module.default;
  if (!table) throw new Error(`${file}: export \`events\` or a default export`);
  return table;
}

const args = process.argv.slice(2);
const expectFail = args.includes("--expect-fail");
const files = args.filter((arg) => !arg.startsWith("--"));
if (files.length === 0) {
  console.error("usage: juice-gate.mjs [--expect-fail] <events.json | events.js> ...");
  process.exit(2);
}

let failed = 0;
let wrong = 0;
for (const file of files) {
  let problems;
  try {
    problems = lintEvents(await load(file));
  } catch (error) {
    console.error(`${file}: cannot read: ${error.message}`);
    process.exit(2);
  }
  if (problems.length) {
    failed += 1;
    console.log(`FAIL ${file}`);
    for (const line of formatProblems(problems)) console.log(`  ${line}`);
    if (!expectFail) wrong += 1;
  } else {
    console.log(`ok   ${file}`);
    if (expectFail) {
      wrong += 1;
      console.log("  expected this table to fail and it passed");
    }
  }
}
console.log(expectFail
  ? `${failed} of ${files.length} negative tables fail as expected.`
  : `${files.length - failed} of ${files.length} event tables pass.`);
process.exit(wrong ? 1 : 0);
