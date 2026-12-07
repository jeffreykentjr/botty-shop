// DOM rectangle dump for the overlap and contrast graders. Mark each HUD element
// with data-ui="<id>"; collectUi() returns one sceneReport().ui row per visible element.

const round = (n) => Math.round(n * 100) / 100;

/** Parse a computed CSS colour ("rgb(…)", "rgba(…)", "color(srgb …)") to [r, g, b, a] with 0-255 channels. */
export function parseColor(text) {
  if (!text) return null;
  const value = String(text).trim();
  let match = value.match(/^rgba?\(([^)]+)\)$/i);
  if (match) {
    const parts = match[1].split(/[\s,/]+/).filter(Boolean).map(Number);
    if (parts.length < 3 || parts.some(Number.isNaN)) return null;
    return [parts[0], parts[1], parts[2], parts.length > 3 ? parts[3] : 1];
  }
  match = value.match(/^color\(srgb\s+([^)]+)\)$/i);
  if (match) {
    const parts = match[1].split(/[\s/]+/).filter(Boolean).map(Number);
    if (parts.length < 3 || parts.some(Number.isNaN)) return null;
    return [parts[0] * 255, parts[1] * 255, parts[2] * 255, parts.length > 3 ? parts[3] : 1];
  }
  if (value === "transparent") return [0, 0, 0, 0];
  return null;
}

/** Composite a over b; both [r, g, b, a]. */
export function over(a, b) {
  const alpha = a[3] + b[3] * (1 - a[3]);
  if (alpha <= 0) return [0, 0, 0, 0];
  const mix = (i) => (a[i] * a[3] + b[i] * b[3] * (1 - a[3])) / alpha;
  return [mix(0), mix(1), mix(2), alpha];
}

const rgb = (c) => [Math.round(c[0]), Math.round(c[1]), Math.round(c[2])];

function ownText(element) {
  let text = "";
  for (const node of element.childNodes) if (node.nodeType === 3) text += node.textContent;
  return text.replace(/\s+/g, " ").trim();
}

/**
 * One row per visible [data-ui] element: the contract fields (id, rect, opaque, diegetic)
 * plus what the graders read: text, font_px, font_weight, color, background, clipped,
 * overflow, parent, action, highlight, allow_overlap.
 * background is null when no opaque CSS background sits behind the element (for example
 * text over the canvas); the contrast grader then measures it from the capture. Under opacity
 * below 1, a filter or a blend mode on the element or an ancestor, color is left out and
 * background is null, so both are measured from the capture.
 */
export function collectUi(root = globalThis.document, selector = "[data-ui]") {
  if (!root) return [];
  const view = root.defaultView ?? globalThis;
  const rows = [];
  for (const element of root.querySelectorAll(selector)) {
    const style = view.getComputedStyle(element);
    const box = element.getBoundingClientRect();
    if (style.display === "none" || style.visibility === "hidden" || Number(style.opacity) === 0) continue;
    if (box.width <= 0 || box.height <= 0) continue;
    let hidden = false;
    // Opacity, a filter or a blend mode on the element or an ancestor changes the painted colours,
    // so the declared ones are not what the player sees: measure ink and ground from the capture.
    const altered = (s) => Number(s.opacity) < 1 || (s.filter && s.filter !== "none") || (s.mixBlendMode && s.mixBlendMode !== "normal");
    let composited = altered(style);
    for (let up = element.parentElement; up; up = up.parentElement) {
      const s = view.getComputedStyle(up);
      if (s.display === "none" || s.visibility === "hidden" || Number(s.opacity) === 0) { hidden = true; break; }
      if (altered(s)) composited = true;
    }
    if (hidden) continue;

    // Effective background: composite what is painted under the element's centre, top
    // down, until it is opaque. A canvas, image or gradient there means "measure the pixels".
    let background = [0, 0, 0, 0];
    const centre = [box.left + box.width / 2, box.top + box.height / 2];
    const stack = typeof root.elementsFromPoint === "function" ? root.elementsFromPoint(centre[0], centre[1]) : [];
    const at = stack.indexOf(element);
    const under = at >= 0 ? stack.slice(at) : [];
    if (!under.length) for (let up = element; up; up = up.parentElement) under.push(up);
    for (const layer of under) {
      if (background[3] >= 0.999) break;
      const s = view.getComputedStyle(layer);
      const picture = /^(canvas|img|video|svg|picture)$/i.test(layer.tagName) || (s.backgroundImage && s.backgroundImage !== "none");
      if (picture) { background = null; break; }
      const colour = parseColor(s.backgroundColor);
      if (colour && colour[3] > 0) background = over(background, colour);
    }
    const own = parseColor(style.backgroundColor);
    const nested = element.querySelector(selector);
    const text = (element.dataset.uiText ?? (nested ? ownText(element) : element.innerText || ownText(element))).replace(/\s+/g, " ").trim();
    const solid = background && background[3] >= 0.999;
    const ink = parseColor(style.color);
    const parent = element.parentElement?.closest(selector);
    const hides = (v) => v === "hidden" || v === "clip";
    const row = {
      id: element.dataset.ui || element.id || `ui-${rows.length}`,
      rect: [round(box.left), round(box.top), round(box.width), round(box.height)],
      opaque: Boolean(own && own[3] >= 0.999),
      diegetic: element.dataset.diegetic || "non-diegetic",
    };
    const name = (element.getAttribute?.("aria-label") ?? "").trim() || text;
    if (name) row.name = name;
    if (text) {
      row.text = text;
      row.font_px = round(parseFloat(style.fontSize));
      row.font_weight = Number(style.fontWeight) || 400;
      if (ink && !composited) row.color = rgb(solid ? over(ink, background) : ink);
      row.background = solid && !composited ? rgb(background) : null;
    }
    const wide = element.scrollWidth > element.clientWidth + 1;
    const tall = element.scrollHeight > element.clientHeight + 1;
    if (wide || tall) {
      if ((wide && hides(style.overflowX)) || (tall && hides(style.overflowY)) || style.textOverflow === "ellipsis") row.clipped = true;
      else row.overflow = true;
    }
    if (parent) row.parent = parent.dataset.ui || parent.id;
    if (element.dataset.action) row.action = element.dataset.action;
    // An inactive control is exempt from WCAG text contrast (1.4.3); the grader skips it.
    if (element.disabled === true || element.getAttribute?.("aria-disabled") === "true") row.disabled = true;
    if (element.dataset.highlight !== undefined && element.dataset.highlight !== "false") row.highlight = true;
    // data-allow-overlap="id1 id2" excuses those rows; a bare data-allow-overlap excuses every row.
    if (element.dataset.allowOverlap !== undefined) {
      const ids = element.dataset.allowOverlap.split(/[\s,]+/).filter(Boolean);
      row.allow_overlap = ids.length ? ids : true;
    }
    rows.push(row);
  }
  return rows;
}

/**
 * Accessible names of the [data-ui] elements the accessibility tree exposes: everything not
 * removed by display: none, visibility: hidden or aria-hidden. An element can be in this list
 * and absent from collectUi() (zero size, opacity 0): the tree reads it and nothing paints it.
 */
export function collectAx(root = globalThis.document, selector = "[data-ui]") {
  if (!root) return [];
  const view = root.defaultView ?? globalThis;
  const names = [];
  for (const element of root.querySelectorAll(selector)) {
    let exposed = true;
    for (let up = element; up; up = up.parentElement) {
      const s = view.getComputedStyle(up);
      if (s.display === "none" || s.visibility === "hidden" || up.getAttribute?.("aria-hidden") === "true") { exposed = false; break; }
    }
    if (!exposed) continue;
    const nested = element.querySelector(selector);
    const text = (element.dataset.uiText ?? (nested ? ownText(element) : element.innerText || ownText(element))).replace(/\s+/g, " ").trim();
    const name = (element.getAttribute?.("aria-label") ?? "").trim() || text;
    if (name) names.push(name);
  }
  return names;
}
