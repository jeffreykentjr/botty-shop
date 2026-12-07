// Build the showcase into demos/showcase/site/ as a static site.
//
//   node demos/showcase/build.mjs [--out DIR] [--check]
//
// The output is committed and served from any subpath: every URL is relative,
// every file but index.html carries a content hash in its name, and no .json,
// .md or .py file is written (the catalog and the sound list are inlined into
// the script). --check builds into a scratch directory and fails unless the
// result is byte-identical to the committed site.
//
// The catalog comes from the Coachworks kit: the twelve released editions give
// each body's mount frames and stock parts, library.json gives the parts, and
// each GLB is copied only after its digest matches the release.
import { build } from "esbuild";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "../..");
const args = process.argv.slice(2);
const check = args.includes("--check");
const committed = path.join(here, "site");
const out = check ? fs.mkdtempSync(path.join(os.tmpdir(), "showcase-")) : path.resolve(args.includes("--out") ? args[args.indexOf("--out") + 1] : committed);
const kit = path.join(root, "kits/coachworks");

const library = JSON.parse(fs.readFileSync(path.join(kit, "library.json"), "utf8"));
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");

const PAINT_NAMES = {
  "town-three": "Fern", "parcel-mini": "Saffron", "city-coupe": "Brick", "touring-estate": "Harbor",
  "club-saloon": "Oxblood", "longroof": "Sand", "coast-gt": "Petrol", "panel-van": "Sage",
  "trail-pickup": "Copper", "paddock-sprint": "Clay", "endurance-gt": "Slate", "barchetta": "Mustard",
};
const BODY_ORDER = ["town-three", "parcel-mini", "city-coupe", "touring-estate", "club-saloon", "longroof",
  "coast-gt", "panel-van", "trail-pickup", "paddock-sprint", "endurance-gt", "barchetta"];
const SLOTS = ["Front", "Lamp", "Wing", "Cargo", "FrontAxle", "RearAxle"];

function glbJson(bytes) {
  const length = bytes.readUInt32LE(12);
  return JSON.parse(bytes.subarray(20, 20 + length).toString("utf8"));
}
function srgbHex(linear) {
  const c = linear.slice(0, 3).map((x) => (x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055));
  return "#" + c.map((x) => Math.round(Math.min(1, Math.max(0, x)) * 255).toString(16).padStart(2, "0")).join("");
}
const title = (s) => s.split("-").map((w) => w[0].toUpperCase() + w.slice(1)).join(" ");

fs.rmSync(out, { recursive: true, force: true });
fs.mkdirSync(out, { recursive: true });

/** Write bytes under a hashed name: dir/stem.<8 hex>.ext. Returns the relative URL. */
function emit(dir, name, bytes) {
  const ext = path.extname(name), stem = path.basename(name, ext);
  const rel = `${dir}/${stem}.${digest(bytes).slice(0, 8)}${ext}`;
  fs.mkdirSync(path.join(out, dir), { recursive: true });
  fs.writeFileSync(path.join(out, rel), bytes);
  return rel;
}
const released = (file) => {
  const bytes = fs.readFileSync(path.join(kit, file));
  const row = [...Object.values(library.parts), ...Object.values(library.supplier)].find((p) => p.file === file);
  if (digest(bytes) !== row.sha256) throw new Error(`${file} differs from its released digest`);
  return emit("parts", path.basename(file), bytes);
};

const bodies = BODY_ORDER.map((name) => {
  const edition = JSON.parse(fs.readFileSync(path.join(kit, "editions", `${name}.json`), "utf8"));
  const slots = edition.bom.slots;
  const frame = (slot) => slots[slot].frames[0].translation_m;
  const id = (slot) => slots[slot].id;
  const part = library.parts[id("Body")];
  const paint = glbJson(fs.readFileSync(path.join(kit, part.file))).materials.find((m) => m.name === "BodyPaint");
  return {
    id: id("Body"), name, title: title(name), family: library.designs[name].family,
    file: released(part.file), dims: part.dimensions_m,
    paint: { name: PAINT_NAMES[name], color: srgbHex(paint.pbrMetallicRoughness.baseColorFactor) },
    frames: {
      ...Object.fromEntries(SLOTS.map((slot) => [slot, frame(`Equipment__${slot}`)])),
      WheelFL: frame("WheelFL__Tire"), WheelFR: frame("WheelFR__Tire"), WheelRL: frame("WheelRL__Tire"), WheelRR: frame("WheelRR__Tire"),
    },
    stock: {
      rim: id("WheelFL__Rim"), tire: id("WheelFL__Tire"), front: id("Equipment__Front"), lamp: id("Equipment__Lamp"),
      wing: id("Equipment__Wing"), cargo: id("Equipment__Cargo"), axle: id("Equipment__FrontAxle"),
    },
  };
});
const parts = {};
for (const [pid, part] of Object.entries(library.parts)) {
  if (part.kind === "body") continue;
  (parts[part.kind] ??= []).push({ id: pid, name: part.name, title: title(part.name), file: released(part.file), dims: part.dimensions_m });
}
for (const [pid, part] of Object.entries(library.supplier)) {
  parts[part.kind].push({ id: pid, name: part.name, title: title(part.name), file: released(part.file), dims: part.dimensions_m,
    supplier: true, sidewall_extension_m: part.sidewall_extension_m });
}
const catalog = { version: 1, license: library.license, paints: bodies.map((b) => ({ ...b.paint, body: b.name })), bodies, parts };

const pack = JSON.parse(fs.readFileSync(path.join(here, "assets/audio/pack.json"), "utf8"));
const sounds = Object.fromEntries(Object.entries(pack).map(([event, files]) =>
  [event, files.map((f) => emit("audio", f, fs.readFileSync(path.join(here, "assets/audio", f))))]));

const inline = {
  name: "inline-data",
  setup(b) {
    b.onResolve({ filter: /^virtual:(catalog|sounds)$/ }, (a) => ({ path: a.path, namespace: "inline" }));
    b.onLoad({ filter: /.*/, namespace: "inline" }, (a) => ({
      contents: `export default ${JSON.stringify(a.path === "virtual:catalog" ? catalog : sounds)};`, loader: "js",
    }));
  },
};
const bundle = await build({
  entryPoints: [path.join(here, "src/main.js")],
  bundle: true, format: "esm", target: "es2022", minify: true, write: false,
  legalComments: "none", charset: "utf8", plugins: [inline], logLevel: "warning",
  define: { "import.meta.env": "undefined" },
});
const app = emit(".", "app.js", Buffer.from(bundle.outputFiles[0].contents)).replace("./", "");

let css = fs.readFileSync(path.join(here, "style.css"), "utf8");
for (const f of fs.readdirSync(path.join(here, "assets/fonts")).filter((f) => f.endsWith(".woff2")).sort()) {
  css = css.replaceAll(`fonts/${f}`, emit("fonts", f, fs.readFileSync(path.join(here, "assets/fonts", f))));
}
const style = emit(".", "style.css", Buffer.from(css)).replace("./", "");
const html = fs.readFileSync(path.join(here, "index.html"), "utf8").replace("style.css", style).replace("app.js", app);
fs.writeFileSync(path.join(out, "index.html"), html);
const licenses = [
  fs.readFileSync(path.join(here, "LICENSES.txt"), "utf8"),
  "three.js\n\n" + fs.readFileSync(path.join(here, "node_modules/three/LICENSE"), "utf8"),
  "Rapier\n\n" + fs.readFileSync(path.join(here, "node_modules/@dimforge/rapier3d-compat/LICENSE"), "utf8"),
  "Barlow fonts\n\n" + fs.readFileSync(path.join(here, "assets/fonts/OFL.txt"), "utf8"),
  "Coachworks parts\n\n" + fs.readFileSync(path.join(kit, "LICENSE.txt"), "utf8"),
  "harness and juice-kit\n\n" + fs.readFileSync(path.join(here, "vendor/game-dev/LICENSE"), "utf8"),
].join("\n\n----------------------------------------------------------------\n\n");
fs.writeFileSync(path.join(out, "LICENSES.txt"), licenses);

const listing = [];
const walk = (dir) => {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) walk(p);
    else listing.push([path.relative(out, p), fs.statSync(p).size, digest(fs.readFileSync(p))]);
  }
};
walk(out);
const total = listing.reduce((n, [, size]) => n + size, 0);
const largest = listing.reduce((a, b) => (b[1] > a[1] ? b : a));
const bad = listing.filter(([f]) => /\.(json|md|py)$/.test(f));
if (bad.length) throw new Error(`forbidden file types in output: ${bad.map(([f]) => f).join(", ")}`);
if (largest[1] > 10e6) throw new Error(`${largest[0]} is over 10 MB`);

if (check) {
  const mine = [];
  const walkCommitted = (dir) => {
    if (!fs.existsSync(dir)) return;
    for (const entry of fs.readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      const p = path.join(dir, entry.name);
      if (entry.isDirectory()) walkCommitted(p);
      else mine.push([path.relative(committed, p), fs.statSync(p).size, digest(fs.readFileSync(p))]);
    }
  };
  walkCommitted(committed);
  fs.rmSync(out, { recursive: true, force: true });
  if (JSON.stringify(mine) !== JSON.stringify(listing)) {
    const a = new Set(mine.map((r) => r.join(" "))), b = new Set(listing.map((r) => r.join(" ")));
    for (const r of a) if (!b.has(r)) console.error(`committed only: ${r}`);
    for (const r of b) if (!a.has(r)) console.error(`rebuilt only:   ${r}`);
    console.error("demos/showcase/site/ is stale: run node demos/showcase/build.mjs and commit the result");
    process.exit(1);
  }
  console.log(`demos/showcase/site/ matches a fresh build: ${listing.length} files, ${(total / 1e6).toFixed(2)} MB`);
} else {
  console.log(`built ${path.relative(root, out) || out}: ${listing.length} files, ${(total / 1e6).toFixed(2)} MB, largest ${largest[0]} ${(largest[1] / 1e6).toFixed(2)} MB`);
}
