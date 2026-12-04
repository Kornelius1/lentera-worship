import { FIELDS, getPath, setPath, styleOf } from "./fields.js";
import { ed, L, fireEd } from "./session.js";
import { push } from "./history.js";
import { el } from "./dom.js";
import { renderAllThumbs } from "./filmstrip.js";

const SKIP = new Set(["text", "path", "rect.x", "rect.y"]);
const clip = new Map();

const raw = (l, p) =>
  p.startsWith("style.") ? styleOf(l)[p.slice(6)] : getPath(l, p);

function entries(grp, l) {
  const out = [];
  for (const f of FIELDS) {
    if (f.grp !== grp || (f.when && !f.when(l))) continue;
    for (const it of f.t === "line" ? f.items : [f]) {
      if (it.path && !SKIP.has(it.path)) out.push(it);
    }
  }
  return out;
}

export const hasStyle = (grp, l) => entries(grp, l).length > 0;

function pick(grp, l) {
  return Object.fromEntries(
    entries(grp, l).map((f) => [f.path, structuredClone(raw(l, f.path))]),
  );
}

function put(grp, l, vals) {
  let hit = false;
  for (const f of entries(grp, l)) {
    if (!(f.path in vals)) continue;
    setPath(l, f.path, structuredClone(vals[f.path]));
    hit = true;
  }
  return hit;
}

function apply(grp, vals, targets) {
  let n = 0;
  for (const l of targets) if (put(grp, l, vals)) n++;
  if (n) {
    push();
    fireEd("changed");
    fireEd("structure");
    renderAllThumbs();
  }
  return n;
}

const everyLayer = () => ed.items.flatMap((it) => it.layers);

let toastT;
function toast(msg) {
  if (!ed.root) return;
  ed.root.querySelector(".ed-toast")?.remove();
  const t = el("div", "ed-toast", msg);
  ed.root.appendChild(t);
  clearTimeout(toastT);
  toastT = setTimeout(() => t.remove(), 1800);
}

export function styleBar(grp) {
  const bar = el("div", "ed-stylebar");
  const src = () => L()[ed.sel] || null;

  const actions = [
    [
      "Apply to group",
      () => {
        const s = src();
        if (!s) return "Select a layer first.";
        const n = apply(
          grp,
          pick(grp, s),
          everyLayer().filter((l) => l !== s),
        );
        return n ? `${grp} applied to ${n} layer(s).` : "No matching layers.";
      },
    ],
    [
      "Copy",
      () => {
        const s = src();
        if (!s) return "Select a layer first.";
        clip.set(grp, pick(grp, s));
        return `${grp} copied.`;
      },
    ],
    [
      "Paste",
      () => {
        const s = src();
        if (!clip.has(grp)) return `No ${grp} copied yet.`;
        if (!s) return "Select a layer first.";
        const n = apply(grp, clip.get(grp), [s]);
        return n ? `${grp} pasted.` : "Nothing to paste to this layer.";
      },
    ],
    [
      "Paste to group",
      () => {
        if (!clip.has(grp)) return `No ${grp} copied yet.`;
        const n = apply(grp, clip.get(grp), everyLayer());
        return n ? `${grp} pasted to ${n} layer(s).` : "No matching layers.";
      },
    ],
  ];

  for (const [label, fn] of actions) {
    const b = el("button", "ed-btn", label);
    b.type = "button";
    b.addEventListener("click", () => {
      try {
        toast(fn());
      } catch (err) {
        console.error(err);
        toast("Error: " + (err?.message || err));
      }
    });
    bar.appendChild(b);
  }
  return bar;
}
