// Load the built site, take a garage shot and a driving shot.
import path from "node:path";
import fs from "node:fs";
import { fileURLToPath } from "node:url";
import { serve, open, sleep } from "./lib.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const site = path.resolve(here, "../site");
const out = path.resolve(here, "../../../target/showcase-shots");
fs.mkdirSync(out, { recursive: true });
const gpu = process.argv.includes("--gpu");
const { server, url } = await serve(site);
const { browser, page, errors } = await open(url, { gpu, query: "harness=1" });
await sleep(1500);
await page.screenshot({ path: path.join(out, "smoke-garage.png") });
console.log(JSON.stringify(await page.evaluate(() => window.__game.state()), null, 1).slice(0, 1500));
await page.keyboard.press("Enter");
await sleep(1500);
await page.keyboard.down("KeyW");
await sleep(2500);
await page.screenshot({ path: path.join(out, "smoke-drive.png") });
await page.keyboard.up("KeyW");
console.log(JSON.stringify((await page.evaluate(() => window.__game.state())).car));
console.log("errors", errors);
await browser.close();
server.close();
