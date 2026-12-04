import fs from "node:fs/promises";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";

const here = path.dirname(fileURLToPath(import.meta.url));
const repo = path.resolve(here, "../..");
const assets = path.join(repo, "evidence/cars");
const workshop = path.join(repo, "demos/web");
const require = createRequire(path.join(workshop, "package.json"));
const { chromium } = require("playwright");
const { build } = require("esbuild");
const fixtureNames = ["street-v1", "rally-v1", "rally-v2", "rally-offset"];
const sha256 = b => createHash("sha256").update(b).digest("hex");
const fixtureBytes = new Map(await Promise.all(fixtureNames.map(async name => [
  name+".glb", await fs.readFile(path.join(assets,name+".glb"))
])));
const js = await build({
  entryPoints: [path.join(here, "browser.js")], write: false, bundle: true,
  nodePaths: [path.join(workshop, "node_modules")], format: "esm", target: "es2022", logLevel: "silent"
});
const pageHTML = `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Botty Shop vehicle comparison</title>
<style>
*{box-sizing:border-box}body{margin:0;color:#262b29;background:#f4f3ed;font-family:system-ui,sans-serif}
main{display:grid;grid-template-columns:1fr 1fr;gap:1px;background:#c9cac5}
figure{margin:0;min-width:0;background:#f4f3ed}img{display:block;width:100%;height:auto}
figcaption{border-top:1px solid #c9cac5;padding:20px 28px 23px;min-height:100px}
h2{font-size:24px;letter-spacing:-.6px;font-weight:630;line-height:1.16;margin:0 0 5px}
p{color:#545854;font-size:16px;line-height:1.4;margin:0}
</style></head><body><main>${'<figure><img alt=""><figcaption><h2></h2><p></p></figcaption></figure>'.repeat(2)}</main>
<script type="module" src="/probe.js"></script></body></html>`;
const binary = process.env.CHROMIUM_PATH || ["chromium-browser", "chromium", "google-chrome"]
  .map(c => { try { return execFileSync("which",[c],{ stdio:["ignore","pipe","ignore"] }).toString().trim(); } catch { return ""; } })
  .find(Boolean);
if (!binary) throw new Error("Set CHROMIUM_PATH to a Chromium executable");
const args = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"];
const browser = await chromium.launch({ executablePath: binary, args });
const pair = (id, name, caption) => ({id, name, caption});
const plates = [
  ["family", pair("street-v1","Street · v1","Teal street body with the original front."),
             pair("rally-v1","Rally · v1","Orange rally body with the same front and wheels.")],
  ["front", pair("rally-v1","Rally · original front","First assembly, before the rally-only swap."),
            pair("rally-v2","Rally · replacement front","Second assembly, at the same camera and scale.")],
  ["offset", pair("rally-v2","Rally · centered wheel","The front-left hub sits at the original mount."),
             pair("rally-offset","Rally · displaced wheel","The same wheel sits 550 mm farther outboard.")],
  ["offset-plan",pair("rally-v2","Rally · plan view","Both front hubs sit 987 mm from the centerline."),
                 pair("rally-offset","Rally · plan view","Left hub at 1,537 mm. Right hub still at 987 mm."),"top"],
  ["paint", pair("street-v1","Street · source color","The sibling retains the material from the exported car."),
            pair("isolated","Street · instance override","Only this instance uses the pink BodyPaint copy.")]
];
try {
  const ctx = await browser.newContext({viewport:{width:1441,height:600}, deviceScaleFactor:1});
  // Intercept everything. Only these in-memory bytes are visible to the test browser.
  await ctx.route("**/*", async route => {
    const url = new URL(route.request().url());
    if (url.origin !== "http://botty.test") return route.abort();
    if (url.pathname === "/") return route.fulfill({contentType:"text/html",body:pageHTML});
    if (url.pathname === "/probe.js") return route.fulfill({contentType:"text/javascript",body:js.outputFiles[0].text});
    const glb = fixtureBytes.get(url.pathname.slice(1));
    return glb ? route.fulfill({contentType:"model/gltf-binary",body:glb}) : route.fulfill({status:404,body:"Unknown fixture"});
  });
  const page = await ctx.newPage();
  const errors = [];
  page.on("pageerror", err => { errors.push(err.message); console.error(err); });
  await page.goto("http://botty.test/");
  await page.waitForFunction(() => typeof window.plate === "function",{},{timeout:90000});
  const report = await page.evaluate(() => window.report);
  report.chromium = browser.version();
  report.chromiumArgs = args;
  report.dependencies = Object.fromEntries(await Promise.all(["three","playwright","esbuild"].map(async name =>
    [name, JSON.parse(await fs.readFile(path.join(workshop,"node_modules",name,"package.json"),"utf8")).version])));
  report.files = Object.fromEntries([...fixtureBytes].map(([name,bytes]) => [name,{bytes:bytes.length,sha256:sha256(bytes)}]));
  report.captures = {};
  for (const [name, left, right, view] of plates) {
    await page.evaluate(async ([a,b,v]) => window.plate(a,b,v),[left,right,view]);
    const png = await page.locator("main").screenshot({path:path.join(repo,"evidence/inspections","three-"+name+".png")});
    report.captures["three-"+name+".png"] = {sha256:sha256(png),left:left.id,right:right.id,view:view||"front-left"};
  }
  if (errors.length) throw new Error(errors.join("\n"));
  await fs.writeFile(path.join(repo,"evidence/inspections/three.json"),JSON.stringify(report,null,2)+"\n");
  console.log(JSON.stringify({chromium:report.chromium,driver:report.graphics,paint:report.paintProbe,frontLeftDelta:report.frontLeftDelta,pixelChanges:report.renderChangedPixels}));
} finally {
  await browser.close();
}
