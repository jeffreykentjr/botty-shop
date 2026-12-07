// Bundle the rigid assembly and fit adapters and collect redistribution
// notices for every package either bundle contains.
import { build } from "esbuild";
import fs from "node:fs";
import path from "node:path";
const result = await build({
  entryPoints: ["compose.mjs"],
  outfile: "worker.mjs",
  bundle: true,
  platform: "node",
  target: "node22",
  format: "esm",
  minify: true,
  metafile: true,
  banner: {
    js: "import {createRequire} from 'node:module'; const require=createRequire(import.meta.url);",
  },
  mainFields: ["module", "main"],
  external: ["sharp"],
  legalComments: "eof",
});
// The fit adapter is a separate bundle so the composer's digest does not change with it.
const fit = await build({
  entryPoints: ["fit.mjs"],
  outfile: "fit-worker.mjs",
  bundle: true,
  platform: "node",
  target: "node22",
  format: "esm",
  minify: true,
  metafile: true,
  banner: {
    js: "import {createRequire} from 'node:module'; const require=createRequire(import.meta.url);",
  },
  mainFields: ["module", "main"],
  external: ["sharp"],
  legalComments: "eof",
});
const packages = new Set();
for (const [input, contribution] of [
  ...Object.entries(result.metafile.outputs["worker.mjs"].inputs),
  ...Object.entries(fit.metafile.outputs["fit-worker.mjs"].inputs),
]) {
  if (!input.startsWith("node_modules/") || !contribution.bytesInOutput)
    continue;
  let dir = path.dirname(input);
  while (!fs.existsSync(path.join(dir, "package.json")))
    dir = path.dirname(dir);
  while (!JSON.parse(fs.readFileSync(path.join(dir, "package.json"))).name)
    dir = path.dirname(dir);
  packages.add(dir);
}
let notices = "";
for (const dir of [...packages].sort()) {
  const name = fs.readdirSync(dir).find((s) => /^licen[cs]e(?:\.|$)/i.test(s));
  if (!name) throw Error("Missing license for " + dir);
  const extra = fs.existsSync(path.join(dir, "NOTICES"))
    ? fs.readFileSync(path.join(dir, "NOTICES"), "utf8")
    : "";
  notices +=
    extra +
    "\n" +
    dir.slice(13) +
    "\n" +
    fs.readFileSync(path.join(dir, name), "utf8") +
    "\n";
}
fs.writeFileSync("NOTICES.txt", notices);
