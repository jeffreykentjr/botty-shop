// Shared command-line plumbing for the gd-* commands.

import { parseArgs } from "node:util";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

export const KIT = dirname(dirname(fileURLToPath(import.meta.url)));
export const GRADE = join(KIT, "graders", "grade.py");

/** Parse flags; print usage and exit 2 on a bad flag or --help. */
export function flags(usage, options, argv = process.argv.slice(2)) {
  let parsed;
  try {
    parsed = parseArgs({ args: argv, options: { help: { type: "boolean", short: "h" }, ...options }, allowPositionals: true });
  } catch (error) {
    process.stderr.write(`${error.message}\n\n${usage}\n`);
    process.exit(2);
  }
  if (parsed.values.help) { process.stdout.write(`${usage}\n`); process.exit(0); }
  return parsed;
}

export function need(values, usage, ...names) {
  const missing = names.filter((name) => values[name] === undefined);
  if (missing.length) {
    process.stderr.write(`missing ${missing.map((name) => `--${name}`).join(", ")}\n\n${usage}\n`);
    process.exit(2);
  }
}

export function number(value, name, fallback) {
  if (value === undefined) return fallback;
  const n = Number(value);
  if (!Number.isFinite(n)) { process.stderr.write(`--${name} needs a number, got ${value}\n`); process.exit(2); }
  return n;
}

/** Run one Python grader; returns { ok, status, stdout, stderr }. */
export function grade(args, { python = process.env.PYTHON ?? "python3" } = {}) {
  const result = spawnSync(python, [GRADE, ...args], { encoding: "utf8" });
  if (result.error) return { ok: false, status: 2, stdout: "", stderr: String(result.error.message) };
  return { ok: result.status === 0, status: result.status, stdout: result.stdout, stderr: result.stderr };
}

/** Fail the process after a rejected promise with one line, not a stack. */
export function main(run) {
  run().then((code) => { process.exitCode = code ?? 0; }, (error) => {
    process.stderr.write(`${error?.stack && process.env.GD_DEBUG ? error.stack : error?.message ?? error}\n`);
    process.exitCode = 2;
  });
}
