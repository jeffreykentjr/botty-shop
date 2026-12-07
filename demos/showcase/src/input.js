// Keyboard and gamepad. Driving input is continuous; menu input is discrete
// presses. Both are turned into actions and sent through window.__game.act by
// the game, so a scripted run and a player take the same path.
const DEAD = 0.15;
const deadzone = (v) => (Math.abs(v) < DEAD ? 0 : Math.sign(v) * (Math.abs(v) - DEAD) / (1 - DEAD));

export function createInput(target = window) {
  const keys = new Set();
  const presses = [];
  const press = (name) => presses.push(name);
  const KEYMAP = {
    ArrowUp: "up", KeyW: "up", ArrowDown: "down", KeyS: "down", ArrowLeft: "left", KeyA: "left", ArrowRight: "right", KeyD: "right",
    Enter: "confirm", Escape: "back", Backspace: "back", KeyR: "reset", KeyM: "mute", KeyF: "motion",
  };
  target.addEventListener("keydown", (e) => {
    if (e.target?.tagName === "INPUT") return;
    if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Space"].includes(e.code)) e.preventDefault();
    keys.add(e.code);
    if (!e.repeat && KEYMAP[e.code]) press(KEYMAP[e.code]);
    else if (e.repeat && ["left", "right", "up", "down"].includes(KEYMAP[e.code])) press(KEYMAP[e.code]);
  });
  target.addEventListener("keyup", (e) => keys.delete(e.code));
  target.addEventListener("blur", () => keys.clear());

  let padPrev = [];
  let padUsed = false;
  let lastPad = null;
  function pollPad() {
    const pads = navigator.getGamepads ? [...navigator.getGamepads()].filter(Boolean) : [];
    const pad = pads[0];
    if (!pad) return (lastPad = null);
    const b = pad.buttons.map((x) => x.value);
    const edge = (i) => b[i] > 0.5 && !(padPrev[i] > 0.5);
    if (edge(12)) press("up"); if (edge(13)) press("down"); if (edge(14)) press("left"); if (edge(15)) press("right");
    if (edge(0) || edge(9)) press("confirm"); if (edge(1) || edge(8)) press("back"); if (edge(3)) press("reset");
    const lx = deadzone(pad.axes[0] ?? 0);
    // Stick flicks navigate menus too.
    const ly = deadzone(pad.axes[1] ?? 0);
    const prevL = padPrev.axes ?? [0, 0];
    if (lx > 0.6 && prevL[0] <= 0.6) press("right"); if (lx < -0.6 && prevL[0] >= -0.6) press("left");
    if (ly > 0.6 && prevL[1] <= 0.6) press("down"); if (ly < -0.6 && prevL[1] >= -0.6) press("up");
    padPrev = b; padPrev.axes = [lx, ly];
    const drive = { throttle: (b[7] ?? 0) - (b[6] ?? 0), steer: lx, handbrake: Math.max(b[2] ?? 0, b[5] ?? 0) };
    if (Math.abs(drive.throttle) > 0.05 || Math.abs(drive.steer) > 0.05 || drive.handbrake > 0.5) padUsed = true;
    return (lastPad = drive);
  }

  /** Current driving input, quantized so small jitter is not a new action. */
  function drive() {
    const k = (...codes) => codes.some((c) => keys.has(c));
    let throttle = (k("KeyW", "ArrowUp") ? 1 : 0) - (k("KeyS", "ArrowDown") ? 1 : 0);
    let steer = (k("KeyD", "ArrowRight") ? 1 : 0) - (k("KeyA", "ArrowLeft") ? 1 : 0);
    let handbrake = k("Space") ? 1 : 0;
    const pad = lastPad;
    if (pad) {
      if (Math.abs(pad.throttle) > Math.abs(throttle)) throttle = pad.throttle;
      if (Math.abs(pad.steer) > Math.abs(steer)) steer = pad.steer;
      handbrake = Math.max(handbrake, pad.handbrake > 0.5 ? 1 : 0);
    }
    const q = (v) => Math.round(v * 20) / 20;
    return { throttle: q(throttle), steer: q(steer), handbrake };
  }

  return {
    drive,
    poll: pollPad,
    takePresses: () => presses.splice(0),
    get gamepad() { return padUsed; },
  };
}
