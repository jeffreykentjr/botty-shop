// Chromium launch, a static file server and one-isolated-page-per-job helpers.

import { createServer } from "node:http";
import { readFile, stat } from "node:fs/promises";
import { extname, join, normalize, resolve, sep } from "node:path";

const MIME = {
  ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8", ".json": "application/json; charset=utf-8", ".png": "image/png", ".jpg": "image/jpeg",
  ".svg": "image/svg+xml", ".wasm": "application/wasm", ".glb": "model/gltf-binary", ".woff2": "font/woff2",
  ".ogg": "audio/ogg", ".wav": "audio/wav", ".txt": "text/plain; charset=utf-8",
};

/** Serve a directory on 127.0.0.1. roots maps URL prefixes to further directories, e.g. { "/src/": "../src" }. */
export async function serveStatic(dir, { port = 0, roots = {} } = {}) {
  const base = resolve(dir);
  const mounts = Object.entries(roots).map(([prefix, path]) => [prefix, resolve(path)]);
  const server = createServer(async (request, response) => {
    try {
      const pathname = decodeURIComponent(new URL(request.url, "http://x").pathname);
      let root = base, rest = pathname;
      for (const [prefix, path] of mounts) if (pathname.startsWith(prefix)) { root = path; rest = pathname.slice(prefix.length - 1); }
      let file = normalize(join(root, rest));
      if (file !== root && !file.startsWith(root + sep)) { response.writeHead(403).end(); return; }
      if ((await stat(file)).isDirectory()) file = join(file, "index.html");
      const body = await readFile(file);
      response.writeHead(200, { "content-type": MIME[extname(file).toLowerCase()] ?? "application/octet-stream", "cache-control": "no-store" });
      response.end(body);
    } catch {
      response.writeHead(404, { "content-type": "text/plain" }).end("not found");
    }
  });
  await new Promise((done, fail) => { server.once("error", fail); server.listen(port, "127.0.0.1", done); });
  return {
    url: `http://127.0.0.1:${server.address().port}`,
    close: () => new Promise((done) => { server.closeAllConnections?.(); server.close(done); }),
  };
}

// WebGL on SwiftShader: the same pixels on any machine, and no local GPU. gd-clip and the Phaser
// demo use it; set GD_GPU=1 to let Chromium pick its own GL.
export const SOFTWARE_GL = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"];

export async function launch({ args = [], softwareGL = false } = {}) {
  let chromium;
  try {
    ({ chromium } = await import("playwright"));
  } catch {
    throw new Error("Playwright is not installed. Run: npm install --save-dev playwright@1.65.1 && npx playwright install chromium");
  }
  const options = {
    // Stable text rasterisation and colour, so two captures on one machine agree.
    // Partial raster repaints only the damaged part of a tile, which makes edge pixels depend
    // on which intermediate frames happened to be painted: 4 of 100 repeat captures differed
    // by one pixel with it on, 0 of 300 with it off.
    args: ["--font-render-hinting=none", "--disable-lcd-text", "--force-color-profile=srgb", "--hide-scrollbars",
      "--disable-partial-raster", ...(softwareGL && !process.env.GD_GPU ? SOFTWARE_GL : []), ...args],
  };
  if (process.env.CHROMIUM_BIN) options.executablePath = process.env.CHROMIUM_BIN;
  return chromium.launch(options);
}

/** Add or replace query parameters on a URL. */
export function withQuery(url, query) {
  const next = new URL(url);
  for (const [key, value] of Object.entries(query)) if (value !== undefined && value !== null) next.searchParams.set(key, String(value));
  return next.toString();
}

export function timeout(promise, ms, message) {
  let handle;
  const timer = new Promise((_, fail) => { handle = setTimeout(() => fail(new Error(message)), ms); });
  return Promise.race([promise, timer]).finally(() => clearTimeout(handle));
}

/**
 * Open url in a new browser context (no state shared with any other page), wait for
 * window.__game.ready, run job(page), close. Page errors are collected into errors.
 */
export async function withGamePage(browser, url, { viewport = [1280, 800], readyMs = 15000, reducedMotion = "no-preference" } = {}, job) {
  const context = await browser.newContext({
    viewport: { width: viewport[0], height: viewport[1] },
    deviceScaleFactor: 1, locale: "en-US", timezoneId: "UTC", colorScheme: "light", reducedMotion,
  });
  const errors = [];
  try {
    const page = await context.newPage();
    page.on("pageerror", (error) => errors.push(String(error?.message ?? error)));
    page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
    const started = Date.now();
    await page.goto(url, { waitUntil: "load", timeout: readyMs });
    await timeout(page.evaluate(async () => {
      // window.__game may be installed by a module that loads after the load event.
      const real = window.__game?.clock?.real?.setTimeout ?? window.setTimeout;
      for (let i = 0; i < 2000 && !window.__game; i += 1) await new Promise((next) => real(next, 5));
      if (!window.__game) throw new Error("window.__game is not installed");
      await window.__game.ready;
    }), readyMs, `window.__game.ready did not resolve within ${readyMs} ms at ${url}`);
    return await job(page, { errors, ready_ms: Date.now() - started });
  } finally {
    await context.close();
  }
}
