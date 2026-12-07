import assert from "node:assert/strict";
import { test } from "node:test";
import { createJuice, mulberry32 } from "../src/index.js";
import { createCameraShake, createSimStepper, flashTarget } from "../src/three.js";

test("camera shake rotates only, stays under the max angle and restores exactly", () => {
  const juice = createJuice({ rng: mulberry32(2), shake: { maxAngleDeg: 1.5, maxRollDeg: 1 } });
  const camera = { position: { x: 3, y: 4, z: 5 }, rotation: { x: 0.1, y: -0.7, z: 0 } };
  const shake = createCameraShake(juice, camera);
  const rendered = [];
  const renderer = { render: (scene, cam) => rendered.push({ ...cam.rotation }) };

  shake.render(renderer, {});
  assert.deepEqual(rendered[0], { x: 0.1, y: -0.7, z: 0 }, "no trauma, no offset");

  juice.addTrauma(1);
  const max = (1.5 * Math.PI) / 180;
  let moved = false;
  for (let i = 0; i < 60; i += 1) {
    juice.addTrauma(1);
    juice.update(1000 / 60);
    shake.render(renderer, {});
    const seen = rendered[rendered.length - 1];
    assert.ok(Math.abs(seen.x - 0.1) <= max + 1e-12 && Math.abs(seen.y + 0.7) <= max + 1e-12);
    assert.ok(Math.abs(seen.z) <= Math.PI / 180 + 1e-12);
    moved ||= seen.x !== 0.1;
    assert.deepEqual(camera.rotation, { x: 0.1, y: -0.7, z: 0 }, "restored after every frame");
    assert.deepEqual(camera.position, { x: 3, y: 4, z: 5 }, "position is never touched");
  }
  assert.ok(moved);

  // apply() twice without restore() must not accumulate.
  shake.apply();
  shake.apply();
  shake.restore();
  assert.deepEqual(camera.rotation, { x: 0.1, y: -0.7, z: 0 });

  // A throwing render still restores.
  assert.throws(() => shake.render({ render() { throw new Error("lost context"); } }, {}));
  assert.deepEqual(camera.rotation, { x: 0.1, y: -0.7, z: 0 });
});

test("flashTarget tints the emissive and returns it to its base; reduce motion takes the outline path", () => {
  const juice = createJuice();
  const material = { color: { r: 0.2, g: 0.4, b: 0.1 }, emissive: { r: 0, g: 0.1, b: 0 } };
  const mesh = { scale: { x: 1, y: 1, z: 1 } };
  const target = flashTarget(material, { color: { r: 1, g: 0.9, b: 0.8 }, object: mesh });
  assert.equal(target.scale, mesh.scale);
  juice.flash(target, { ms: 80 });
  assert.deepEqual(material.emissive, { r: 1, g: 0.9, b: 0.8 });
  juice.update(40);
  assert.ok(material.emissive.r > 0 && material.emissive.r < 1);
  juice.update(40);
  assert.deepEqual(material.emissive, { r: 0, g: 0.1, b: 0 });
  assert.deepEqual(material.color, { r: 0.2, g: 0.4, b: 0.1 });

  const widths = [];
  const reduced = createJuice({ reduceMotion: true });
  reduced.flash(flashTarget(material, { outline: (value) => widths.push(value) }));
  for (let i = 0; i < 40; i += 1) reduced.update(10);
  assert.deepEqual(material.emissive, { r: 0, g: 0.1, b: 0 }, "the material never flashes");
  assert.ok(Math.max(...widths) > 0.99);
  assert.equal(widths[widths.length - 1], 0);

  const basic = { color: { r: 0.5, g: 0.5, b: 0.5 } };
  juice.update(1000);
  juice.flash(flashTarget(basic));
  assert.deepEqual(basic.color, { r: 1, g: 1, b: 1 });
  assert.throws(() => flashTarget({}), TypeError);
});

test("the sim stepper runs whole fixed steps of hit-pause-scaled time", () => {
  const juice = createJuice();
  let steps = 0;
  const step = createSimStepper(1000 / 60, () => { steps += 1; });
  juice.hitPause(100);
  for (let i = 0; i < 6; i += 1) step(juice.update(1000 / 60)); // 100 ms held
  assert.equal(steps, 0);
  for (let i = 0; i < 6; i += 1) step(juice.update(1000 / 60));
  assert.equal(steps, 6);
});
