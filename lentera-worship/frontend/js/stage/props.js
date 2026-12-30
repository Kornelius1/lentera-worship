import { invoke, convertFileSrc, openDialog } from "../core/tauri.js";
import { loadOutput } from "../../shared/output-state.js";
import { setStatus } from "../core/utils.js";
import { nativeSetProp, nativeClearProps } from "./native-bridge.js";
import { emit } from "../core/bus.js";

const POS = {
  full: {
    name: "Full",
    rect: { x: 0, y: 0, w: 100, h: 100 },
    scale: "SCALE_BEHAVIOR_FILL",
  },
  tl: {
    name: "Top left",
    rect: { x: 2, y: 3, w: 18, h: 18 },
    scale: "SCALE_BEHAVIOR_FIT",
  },
  tr: {
    name: "Top right",
    rect: { x: 80, y: 3, w: 18, h: 18 },
    scale: "SCALE_BEHAVIOR_FIT",
  },
  bl: {
    name: "Bottom left",
    rect: { x: 2, y: 79, w: 18, h: 18 },
    scale: "SCALE_BEHAVIOR_FIT",
  },
  br: {
    name: "Bottom right",
    rect: { x: 80, y: 79, w: 18, h: 18 },
    scale: "SCALE_BEHAVIOR_FIT",
  },
};

const ALPHA = [
  ["auto", "Alpha: auto"],
  ["none", "Alpha: none"],
  ["0", "Alpha: mode 0"],
  ["1", "Alpha: mode 1"],
  ["2", "Alpha: mode 2"],
];

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, Number(v) || 0));
const r1 = (v) => Math.round(v * 10) / 10;

export const exportProps = () => ({
  items: structuredClone(items),
  active: [...active],
});

export async function importProps(data) {
  if (!data || !Array.isArray(data.items)) return;
  await clearProps();
  lastCleared = [];
  items = structuredClone(data.items).filter((x) => x && x.id && x.path);
  await save();
  await restoreProps(data.active || []);
}

function readRatio(it) {
  return new Promise((resolve) => {
    const done = (ar) => resolve(ar > 0 && isFinite(ar) ? ar : 1);
    if (it.kind === "image") {
      const im = new Image();
      im.onload = () => done(im.naturalWidth / im.naturalHeight);
      im.onerror = () => done(1);
      im.src = convertFileSrc(it.path);
      return;
    }
    thumbUrl(it).then((u) => {
      if (!u) return done(1);
      const im = new Image();
      im.onload = () => done(im.naturalWidth / im.naturalHeight);
      im.onerror = () => done(1);
      im.src = u;
    });
  });
}

function boxOf(it) {
  const o = loadOutput();
  const r = it.rect || { x: 2, y: 3, h: 16 };
  const h = clamp(r.h, 1, 100);
  const w = (h * (it.ar || 1) * o.h) / o.w;
  const wc = Math.min(w, 100);
  const hc = wc < w ? (wc * o.w) / ((it.ar || 1) * o.h) : h;
  const x = clamp(r.x, 0, 100 - wc);
  const y = clamp(r.y, 0, 100 - hc);
  return { x, y, w: wc, h: hc };
}

const IMG_EXT = ["png", "jpg", "jpeg", "webp", "gif"];
const VID_EXT = ["mov", "mp4", "webm", "mkv", "m4v"];

let items = [];
const AUTO_H_KEY = "lw-props-auto-h";
const autoH = () => {
  const el = document.getElementById("pr-auto-h");
  return clamp(el ? el.value : 14, 3, 100);
};
let loaded = false;
const active = new Set();
let lastCleared = [];
const listeners = [];
const thumbs = new Map();

const extOf = (p) => (p.split(".").pop() || "").toLowerCase();
const baseOf = (p) => p.split(/[\\/]/).pop() || p;
const notify = () => {
  listeners.forEach((f) => f());
  emit("props-changed");
};

export const activeProps = () => [...active];
export const onPropsChange = (f) => listeners.push(f);

async function save() {
  try {
    await invoke("props_save", { json: JSON.stringify(items, null, 2) });
    emit("props-changed");
  } catch (err) {
    console.error("props_save:", err);
  }
}
async function load() {
  try {
    const raw = await invoke("props_load");
    const v = raw ? JSON.parse(raw) : [];
    items = Array.isArray(v) ? v.filter((x) => x && x.id && x.path) : [];
    for (const it of items) {
      if (!(it.ar > 0)) it.ar = await readRatio(it);
    }
  } catch (err) {
    console.warn("props_load:", err);
    items = [];
  }
  loaded = true;
}

function toSlide(it) {
  const o = loadOutput();
  const p =
    it.pos === "custom"
      ? { rect: boxOf(it), scale: "SCALE_BEHAVIOR_FIT" }
      : POS[it.pos] || POS.full;
  let alpha = null;
  if (it.kind === "video") {
    if (it.alpha === "auto") alpha = extOf(it.path) === "mov" ? 0 : null;
    else if (it.alpha === "none") alpha = null;
    else alpha = Number(it.alpha);
  }
  return {
    width: o.w,
    height: o.h,
    layers: [
      {
        kind: it.kind,
        rect: { ...p.rect },
        z: 0,
        opacity: it.opacity,
        scale: p.scale,
        path: it.path,
        status: "OK",
        looped: it.kind === "video",
        alpha_mode: alpha,
      },
    ],
  };
}

async function push(it) {
  await nativeSetProp(it.id, active.has(it.id) ? toSlide(it) : null);
}

async function toggle(it) {
  if (active.has(it.id)) active.delete(it.id);
  else active.add(it.id);
  await push(it);
  render();
  notify();
}

export async function clearProps() {
  if (!active.size) return;
  lastCleared = [...active];
  active.clear();
  await nativeClearProps();
  render();
  notify();
}

export const propsList = () =>
  items.map((it) => ({ label: it.name, on: active.has(it.id) }));

export const toggleProp = (i) => {
  const it = items[i];
  return it ? toggle(it) : undefined;
};

export async function restoreProps(ids) {
  for (const id of ids) {
    const it = items.find((x) => x.id === id);
    if (!it) continue;
    active.add(id);
    await push(it);
  }
  render();
  notify();
}

export async function toggleClearProps() {
  if (active.size) await clearProps();
  else if (lastCleared.length) await restoreProps(lastCleared);
}

async function thumbUrl(it) {
  if (it.kind === "image") return convertFileSrc(it.path);
  if (thumbs.has(it.path)) return thumbs.get(it.path);
  try {
    const f = await invoke("video_frame_preview", { path: it.path });
    const u = convertFileSrc(f);
    thumbs.set(it.path, u);
    return u;
  } catch {
    return "";
  }
}

async function addFiles() {
  const picked = await openDialog({
    multiple: true,
    filters: [{ name: "Media", extensions: [...IMG_EXT, ...VID_EXT] }],
  });
  if (!picked) return;
  const list = Array.isArray(picked) ? picked : [picked];
  for (const path of list) {
    const ext = extOf(path);
    const kind = VID_EXT.includes(ext)
      ? "video"
      : IMG_EXT.includes(ext)
        ? "image"
        : null;
    if (!kind) continue;
    const entry = {
      id: `prop-${Date.now().toString(36)}-${items.length}`,
      name: baseOf(path),
      kind,
      path,
      pos: "full",
      alpha: "auto",
      opacity: 1,
    };
    entry.ar = await readRatio(entry);
    items.push(entry);
  }
  await save();
  render();
  setStatus("Props added.");
}

async function removeItem(it) {
  if (active.has(it.id)) {
    active.delete(it.id);
    await nativeSetProp(it.id, null);
    notify();
  }
  items = items.filter((x) => x.id !== it.id);
  await save();
  render();
}

async function autoLayout() {
  const list = [...active]
    .map((id) => items.find((x) => x.id === id))
    .filter((it) => it && it.pos !== "full");
  if (!list.length) {
    setStatus("No active props to arrange.");
    return;
  }

  const o = loadOutput();
  const gap = 1;
  const h = autoH();
  const widthOf = (it) => Math.min(96, (h * (it.ar || 1) * o.h) / o.w);

  const first = list[0];
  const r0 =
    first.pos === "custom" ? boxOf(first) : (POS[first.pos] || POS.tr).rect;
  const fromRight = r0.x + r0.w / 2 >= 50;
  const fromBottom = r0.y + r0.h / 2 >= 50;

  const maxW = 96;
  let row = 0;
  let used = 0;
  list.forEach((it) => {
    const w = widthOf(it);
    if (used > 0 && used + gap + w > maxW) {
      row++;
      used = 0;
    }
    const off = used > 0 ? used + gap : 0;
    const x = fromRight ? 98 - w - off : 2 + off;
    const y = fromBottom ? 97 - h - row * (h + gap) : 3 + row * (h + gap);
    it.pos = "custom";
    it.rect = { x: r1(x), y: r1(y), h };
    used = off + w;
  });

  await save();
  await Promise.all(list.map((it) => push(it)));
  render();
  setStatus(
    `Layout arranged from ${fromBottom ? "bottom" : "top"} ${fromRight ? "right" : "left"}.`,
  );
}

function h(tag, attrs = {}, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") el.className = v;
    else if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (v === true) el.setAttribute(k, "");
    else if (v !== false && v != null) el.setAttribute(k, v);
  }
  for (const kid of kids.flat()) el.append(kid);
  return el;
}

function card(it) {
  const on = active.has(it.id);
  const img = h("img", { alt: "" });
  thumbUrl(it).then((u) => {
    if (u) img.src = u;
  });
  const edit = (patch) => {
    Object.assign(it, patch);
    save();
    if (active.has(it.id)) push(it);
  };
  const posSel = h(
    "select",
    {
      onchange: (e) => {
        const v = e.target.value;
        if (v === "custom") {
          const base = (POS[it.pos] || POS.tr).rect;
          if (!it.rect) it.rect = { x: base.x, y: base.y, h: 16 };
        }
        edit({ pos: v });
        render();
      },
    },
    [
      ...Object.entries(POS).map(([k, p]) =>
        h("option", { value: k, selected: it.pos === k }, p.name),
      ),
      h(
        "option",
        { value: "custom", selected: it.pos === "custom" },
        "Custom…",
      ),
    ],
  );
  const controls = [posSel];
  if (it.pos === "custom") {
    it.rect = { x: 2, y: 3, h: 16, ...it.rect };
    const field = (key, label) =>
      h(
        "label",
        { class: "pr-f" },
        h("span", {}, label),
        h("input", {
          type: "number",
          min: "0",
          max: "100",
          step: "0.5",
          value: String(r1(it.rect[key])),
          oninput: (e) => {
            it.rect = { ...it.rect, [key]: clamp(e.target.value, 0, 100) };
            edit({});
          },
        }),
      );
    controls.push(
      h(
        "div",
        { class: "pr-rect" },
        field("x", "X"),
        field("y", "Y"),
        field("h", "H"),
      ),
    );
  }
  if (it.kind === "video") {
    controls.push(
      h(
        "select",
        { onchange: (e) => edit({ alpha: e.target.value }) },
        ALPHA.map(([v, l]) =>
          h("option", { value: v, selected: it.alpha === v }, l),
        ),
      ),
    );
  }
  controls.push(
    h("input", {
      type: "range",
      min: "0.1",
      max: "1",
      step: "0.05",
      value: String(it.opacity),
      title: "Opacity",
      oninput: (e) => edit({ opacity: Number(e.target.value) }),
    }),
  );
  return h(
    "div",
    { class: "pr-card" + (on ? " live" : "") },
    h(
      "button",
      {
        type: "button",
        class: "pr-thumb",
        title: on ? "Click to hide" : "Click to show",
        onclick: () => toggle(it),
      },
      img,
    ),
    h(
      "div",
      { class: "pr-body" },
      h("div", { class: "pr-name", title: it.path }, it.name),
      h("div", { class: "pr-ctl" }, controls),
    ),
    h(
      "button",
      {
        type: "button",
        class: "pr-del",
        title: "Remove prop",
        onclick: () => removeItem(it),
      },
      "✕",
    ),
  );
}

function render() {
  const box = document.getElementById("pr-list");
  if (!box) return;
  if (!items.length) {
    box.replaceChildren(
      h(
        "p",
        { class: "muted" },
        "No props yet. Click Add to choose a logo or alpha video.",
      ),
    );
  } else {
    box.replaceChildren(...items.map(card));
  }
  const b = document.getElementById("tb-props");
  if (b) b.setAttribute("aria-pressed", String(active.size > 0));
}

export async function initProps() {
  await load();
  const dlg = document.getElementById("props-dlg");
  document.getElementById("pr-add")?.addEventListener("click", addFiles);
  document.getElementById("pr-auto")?.addEventListener("click", autoLayout);
  const ah = document.getElementById("pr-auto-h");
  if (ah) {
    try {
      ah.value = localStorage.getItem(AUTO_H_KEY) || "14";
    } catch {}
    ah.addEventListener("change", () => {
      ah.value = String(autoH());
      try {
        localStorage.setItem(AUTO_H_KEY, ah.value);
      } catch {}
    });
  }
  document
    .getElementById("pr-clear")
    ?.addEventListener("click", () => toggleClearProps());
  document
    .getElementById("pr-close")
    ?.addEventListener("click", () => dlg?.close());
  document.getElementById("tb-props")?.addEventListener("click", () => {
    if (!dlg) return;
    if (dlg.open) dlg.close();
    else dlg.show();
  });
  window.addEventListener("lw-open-props", () => {
    if (dlg && !dlg.open) dlg.show();
  });
  render();
}

export const propsLoaded = () => loaded;
