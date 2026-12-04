import fs from "node:fs/promises";
import { createHash } from "node:crypto";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { chromium } from "playwright";
import path from "node:path";
import { fileURLToPath } from "node:url";
const root = path.resolve(
  path.dirname(fileURLToPath(import.meta.url)),
  "../..",
);
const server = spawn(
  "python3",
  ["tools/drive.py", "--port", "0", ...process.argv.slice(2)],
  { cwd: root, stdio: ["ignore", "pipe", "inherit"] },
);
let browser;
try {
  const output = createInterface({ input: server.stdout });
  const first = await Promise.race([
    once(output, "line"),
    once(server, "exit").then(() => {
      throw Error("Track server exited during startup");
    }),
  ]);
  const url = first[0].split(" ")[1];
  browser = await chromium.launch({
    executablePath: process.env.CHROMIUM_PATH || "chromium-browser",
    args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
  });
  const page = await browser.newPage({
    viewport: { width: 1100, height: 660 },
  });
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.goto(url);
  await page.locator("#edition option").first().waitFor({state:"attached"});
  const editions = await page.locator("#edition option").allTextContents();
  const runs = [];
  for (const name of editions) {
    await page.selectOption("#edition", name);
    await page.waitForFunction(
      (n) => document.querySelector("#status").textContent.startsWith(n + " ·"),
      name,
    );
    await page.locator("canvas").click();
    await page.keyboard.down("KeyW");
    await page.keyboard.down("KeyA");
    await page.waitForFunction(
      () => Number(document.querySelector("canvas").dataset.distance) > 0.7,
    );
    await page.keyboard.up("KeyW");
    await page.keyboard.up("KeyA");
    const before = Number(
      await page.locator("canvas").getAttribute("data-paint"),
    );
    await page.click("#paint");
    await page.waitForFunction(
      (v) => Number(document.querySelector("canvas").dataset.paint) > v,
      before,
    );
    const telemetry = await page
      .locator("canvas")
      .evaluate((c) => ({
        distance_m: Number(c.dataset.distance),
        wheel_spin_rad: Number(c.dataset.spin),
      }));
    if (Math.abs(telemetry.wheel_spin_rad) < 1)
      throw Error("Wheels did not rotate");
    const file = await (
      await fetch(new URL("/car/" + name, url))
    ).arrayBuffer();
    runs.push({
      edition: name,
      sha256: createHash("sha256").update(Buffer.from(file)).digest("hex"),
      ...telemetry,
    });
    if (
      process.env.RECORD_DRIVE &&
      (name === "rally-v2" || name === "club-racer")
    ) {
      const capture = "drive-" + name + ".png";
      const pixels = await page.screenshot({path:path.join(root,"evidence/inspections",capture)});
      runs.at(-1).capture = {file:capture,sha256:createHash("sha256").update(pixels).digest("hex")};
    }
    await page.click("#reset");
    await page.waitForFunction(
      () => Number(document.querySelector("canvas").dataset.distance) < 0.001,
    );
  }
  if (editions.includes("rally-v1") && editions.includes("rally-v2")) {
    const garage = new URL("/garage?edition=rally-v1&part=Front&compare=rally-v2", url);
    await page.goto(garage.href);
    await page.waitForFunction(() => document.querySelector("#caption").textContent.includes("nose.sport@2"));
    const uses = await page.locator("#uses a").allTextContents();
    if (uses.length !== 2 || !uses.some(s=>s.includes("Street"))) throw Error("Wrong stock nose installations");
    await page.click("#drive");
    await page.waitForFunction(() => document.querySelector("#edition").value === "rally-v1");
  }
  if (errors.length) throw Error(errors.join("\n"));
  if (process.env.RECORD_DRIVE)
    await fs.writeFile(
      path.join(root, "evidence/drive.json"),
      JSON.stringify({ chromium: browser.version(), runs }, null, 2) + "\n",
    );
  console.log("Drove, steered, painted and reset:", editions.join(", "));
} finally {
  await browser?.close();
  server.kill();
}
