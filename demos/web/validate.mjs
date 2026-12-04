import { createHash } from "node:crypto";
import fs from "node:fs/promises";
import validator from "gltf-validator";
const dir = new URL("../../evidence/cars/", import.meta.url);
const files = {};
for (const name of (await fs.readdir(dir))
  .filter((n) => n.endsWith(".glb"))
  .sort()) {
  const data = await fs.readFile(new URL(name, dir));
  const report = await validator.validateBytes(data, { uri: name });
  const { numErrors, numWarnings } = report.issues;
  if (numErrors || numWarnings) throw Error(JSON.stringify(report.issues));
  files[name] = {
    sha256: createHash("sha256").update(data).digest("hex"),
    numErrors,
    numWarnings,
  };
}
if (process.argv.includes("--record"))
  await fs.writeFile(
    new URL("../../evidence/validation.json", import.meta.url),
    JSON.stringify({ validator: validator.version(), files }, null, 2) + "\n",
  );
console.log("Khronos validator:", Object.keys(files).length, "clean GLBs");
