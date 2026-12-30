import { FIELDS, getPath, setPath, styleOf } from "./fields.js";
import { ed, L, fireEd, onEd } from "./session.js";
import { push } from "./history.js";
import { renderAllThumbs } from "./filmstrip.js";
import { el } from "./dom.js";

const SKIP = new Set(["text", "path"]);
const clip = new Map();
const off = new Map();

const raw = (l, p) =>
  p.startsWith("style.") ? styleOf(l)[p.slice(6)] : getPath(l, p);

const nameOf = (f) => (f.tip ? f.tip.replace(/\s*\(.*\)/, "") : f.label);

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
  const vals = {};
  const names = new Map();
  for (const f of entries(grp, l)) {
    vals[f.path] = structuredClone(raw(l, f.path));
    names.set(f.path, nameOf(f));
  }
  return { vals, names };
}

function put(grp, l, vals, skip) {
  let hit = false;
  for (const f of entries(grp, l)) {
    if (!(f.path in vals) || skip.has(f.path)) continue;
    setPath(l, f.path, structuredClone(vals[f.path]));
    hit = true;
  }
  return hit;
}

function apply(grp, vals, targets, skip) {
  let n = 0;
  for (const l of targets) if (put(grp, l, vals, skip)) n++;
  if (n) {
    push();
    fireEd("changed");
    fireEd("structure");
    renderAllThumbs();
  }
  return n;
}

function selected() {
  const live = new Set(ed.items.flatMap((it) => it.layers));
  if (ed.slides.size > 1)
    return ed.items
      .filter((_, k) => ed.slides.has(k))
      .flatMap((it) => it.layers);
  if (ed.multi.size > 1) return [...ed.multi].filter((l) => live.has(l));
  const s = L()[ed.sel];
  return s ? [s] : [];
}

const everyLayer = () => ed.items.flatMap((it) => it.layers);

function choose(grp, names) {
  return new Promise((resolve) => {
    const disabled = new Set(off.get(grp) || []);
    const boxes = [];
    const rows = [];
    for (const [path, name] of names) {
      const row = el("label", "cf-skip");
      const c = el("input");
      c.type = "checkbox";
      c.checked = !disabled.has(path);
      boxes.push([path, c]);
      row.append(c, el("span", null, name));
      rows.push(row);
    }
    const cancel = el("button", "cf-btn", "Cancel");
    const ok = el("button", "cf-btn", "Paste");
    const btns = el("div", "cf-btns");
    btns.append(cancel, ok);
    const box = el("div", "cf-box");
    box.append(
      el("div", "cf-title", "Paste " + grp),
      el("div", "cf-msg", "Choose what to paste:"),
      ...rows,
      btns,
    );
    const overlay = el("div", "cf-overlay");
    overlay.appendChild(box);
    document.body.appendChild(overlay);

    const finish = (r) => {
      document.removeEventListener("keydown", onKey, true);
      overlay.remove();
      resolve(r);
    };
    const confirm = () => {
      const skip = new Set(boxes.filter(([, c]) => !c.checked).map(([p]) => p));
      off.set(grp, skip);
      finish(skip);
    };
    const onKey = (e) => {
      e.stopPropagation();
      if (e.key === "Escape") finish(null);
      else if (e.key === "Enter" && e.target.tagName !== "BUTTON") confirm();
    };
    cancel.addEventListener("click", () => finish(null));
    ok.addEventListener("click", confirm);
    overlay.addEventListener("mousedown", (e) => {
      if (e.target === overlay) finish(null);
    });
    document.addEventListener("keydown", onKey, true);
    (boxes[0]?.[1] || ok).focus();
  });
}

let toastT;
function toast(msg) {
  if (!ed.root) return;
  ed.root.querySelector(".ed-toast")?.remove();
  const t = el("div", "ed-toast", msg);
  ed.root.appendChild(t);
  clearTimeout(toastT);
  toastT = setTimeout(() => t.remove(), 1800);
}

onEd("restored", () => {
  ed.multi.clear();
  ed.slides.clear();
});

export function styleBar(grp) {
  const bar = el("div", "ed-stylebar");
  const src = () => L()[ed.sel] || null;

  const actions = [
    [
      "Copy",
      "Copy this section from the current layer",
      () => {
        const s = src();
        if (!s) return "Select a layer first.";
        clip.set(grp, pick(grp, s));
        return `${grp} copied.`;
      },
    ],
    [
      "Paste",
      "Paste to the selected layers, choosing what to paste",
      async () => {
        if (!clip.has(grp)) return `No ${grp} copied yet.`;
        const targets = selected();
        if (!targets.length) return "Select a layer first.";
        const { vals, names } = clip.get(grp);
        const skip = await choose(grp, names);
        if (!skip) return null;
        const n = apply(grp, vals, targets, skip);
        return n ? `${grp} pasted to ${n} layer(s).` : "Nothing to paste.";
      },
    ],
    [
      "Paste all",
      "Paste everything to the selected layers, no questions asked",
      () => {
        if (!clip.has(grp)) return `No ${grp} copied yet.`;
        const targets = selected();
        if (!targets.length) return "Select a layer first.";
        const n = apply(grp, clip.get(grp).vals, targets, new Set());
        return n ? `${grp} pasted to ${n} layer(s).` : "Nothing to paste.";
      },
    ],
    [
      "Apply to group",
      "Apply the current layer's section to every layer in the group",
      () => {
        const s = src();
        if (!s) return "Select a layer first.";
        const n = apply(
          grp,
          pick(grp, s).vals,
          everyLayer().filter((l) => l !== s),
          off.get(grp) || new Set(),
        );
        return n ? `${grp} applied to ${n} layer(s).` : "No matching layers.";
      },
    ],
  ];

  for (const [label, tip, fn] of actions) {
    const b = el("button", "ed-btn", label);
    b.type = "button";
    b.title = tip;
    b.addEventListener("click", async () => {
      try {
        const msg = await fn();
        if (msg) toast(msg);
      } catch (err) {
        console.error(err);
        toast("Error: " + (err?.message || err));
      }
    });
    bar.appendChild(b);
  }
  return bar;
}
