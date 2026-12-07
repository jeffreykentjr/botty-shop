// The demo's rules worker: one request, one reply, as a wasm rules worker does it.
// { op: "reset", seed, level } | { op: "act", action }  ->  { ok, reason?, state, legal }
import * as rules from "./rules.mjs";

let state = null;
let lax = false;
const reply = (extra = {}) => postMessage({ ok: true, ...extra, state, legal: rules.actions(state) });

onmessage = ({ data }) => {
  if (data.op === "reset") { state = rules.initial(data.level, data.seed); lax = Boolean(data.lax); reply(); return; }
  if (data.op === "act") {
    try { state = rules.apply(state, data.action, { lax }); reply(); }
    catch (error) { postMessage({ ok: false, reason: error.message, state, legal: rules.actions(state) }); }
  }
};
