// Shared test helpers: serve a directory under a subpath, open Chromium, wait for __game.ready.
import http from "node:http";
import fs from "node:fs";
import path from "node:path";
import { chromium } from "playwright";

const TYPES = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".glb": "model/gltf-binary", ".ogg": "audio/ogg", ".woff2": "font/woff2", ".txt": "text/plain" };

/** Serve dir at http://127.0.0.1:<port><prefix>; like GitHub Pages, paths are case-sensitive and nothing else is special. */
export function serve(dir, prefix = "/demos/botty-shop/") {
  const server = http.createServer((req, res) => {
    const url = decodeURIComponent(new URL(req.url, "http://x").pathname);
    if (url === "/favicon.ico") { res.writeHead(204).end(); return; } // the host site has one at its root
    if (!url.startsWith(prefix)) { res.writeHead(404).end(); return; }
    let file = path.join(dir, url.slice(prefix.length));
    if (url.endsWith("/")) file = path.join(file, "index.html");
    if (!file.startsWith(dir) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.writeHead(404).end(); return; }
    res.writeHead(200, { "content-type": TYPES[path.extname(file)] ?? "application/octet-stream" });
    fs.createReadStream(file).pipe(res);
  });
  return new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve({ server, url: `http://127.0.0.1:${server.address().port}${prefix}` })));
}

/** gpu: true uses the system Chromium on the real GPU; false uses SwiftShader for byte-stable pixels. */
export async function open(url, { gpu = false, viewport = [1280, 800], query = "" } = {}) {
  const args = gpu
    ? ["--use-angle=vulkan", "--enable-features=Vulkan", "--ignore-gpu-blocklist", "--enable-gpu-rasterization", "--autoplay-policy=no-user-gesture-required"]
    : ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--autoplay-policy=no-user-gesture-required"];
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM ?? "/usr/bin/chromium-browser", headless: true, args });
  const page = await browser.newPage({ viewport: { width: viewport[0], height: viewport[1] } });
  const errors = [];
  page.on("pageerror", (e) => errors.push(String(e)));
  page.on("console", (m) => { if (m.type() === "error") errors.push(m.text()); });
  page.on("response", (r) => { if (r.status() >= 400) errors.push(`${r.status()} ${r.url()}`); });
  await page.goto(url + (query ? `?${query}` : ""));
  await page.waitForFunction(() => window.__game, null, { timeout: 30000 });
  await page.evaluate(() => window.__game.ready);
  return { browser, page, errors };
}

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
