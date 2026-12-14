import { invoke, confirmDialog } from "../core/tauri.js";
import {
  nativeScreen,
  nativeScreenOf,
  nativeMonitors,
  nativeIdentify,
  nativeOwnScene,
  nativeShowOf,
} from "./native-bridge.js";

import {
  stageApply,
  stageForget,
  findConnected,
  stageSetLayout,
  stageTimerStart,
  stageTimerToggle,
  stageTimerClear,
} from "./stage-bridge.js";

import { PRESETS, defaultLayout } from "./stage-layouts.js";

const LEGACY_KEY = "lw-audience-screen";

let cfg = null;

const fresh = () => ({
  version: 1,
  screens: [
    {
      id: "audience",
      name: "Audience",
      type: "audience",
      mode: "auto",
      monitor: null,
    },
  ],
});

const toSel = (m) =>
  m ? { name: m.name || "", x: m.x, y: m.y, w: m.w, h: m.h } : null;

function normalize(c) {
  const screens = (c.screens || []).filter((s) => s && s.id);
  if (!screens.some((s) => s.id === "audience")) {
    screens.unshift(fresh().screens[0]);
  }
  for (const s of screens) {
    if (s.type === "stage")
      s.layout = { ...defaultLayout(), ...(s.layout || {}) };
    s.name = s.name || s.id;
    s.type = s.id === "audience" ? "audience" : s.type || "stage";
    s.monitor = s.monitor || null;
    if (!["auto", "monitor", "window"].includes(s.mode)) s.mode = "window";
    if (s.id !== "audience" && s.mode === "auto") s.mode = "window";
    if (s.mode === "monitor" && !s.monitor) s.mode = "window";
  }
  return { version: 1, screens };
}

export const getScreensConfig = () => cfg;

export async function saveScreensConfig() {
  try {
    const json = JSON.stringify(
      cfg,
      (k, v) => (k === "__on" ? undefined : v),
      2,
    );
    await invoke("screens_save", { json });
  } catch (err) {
    console.error("screens_save:", err);
  }
}

async function migrateLegacy(c) {
  try {
    const old = JSON.parse(localStorage.getItem(LEGACY_KEY));
    if (!old) return;
    const aud = c.screens[0];
    if (old.mode === "window") aud.mode = "window";
    if (old.mode === "monitor") {
      const mons = await nativeMonitors();
      const m = mons[Number(old.index) || 0];
      if (m) {
        aud.mode = "monitor";
        aud.monitor = toSel(m);
      }
    }
  } catch {}
}

export async function loadScreensConfig() {
  let parsed = null;
  try {
    const raw = await invoke("screens_load");
    parsed = raw ? JSON.parse(raw) : null;
  } catch (err) {
    console.warn("screens_load:", err);
  }
  if (parsed && Array.isArray(parsed.screens)) {
    cfg = normalize(parsed);
    return cfg;
  }
  cfg = fresh();
  await migrateLegacy(cfg);
  cfg = normalize(cfg);
  await saveScreensConfig();
  return cfg;
}

export async function applyScreen(s) {
  const mode = s.mode === "monitor" && !s.monitor ? "window" : s.mode;
  if (s.type === "stage") return stageApply(s, !!s.__on);
  if (s.id === "audience") return nativeScreen(mode, 0, s.monitor);
  await nativeOwnScene(s.id, false);
  return nativeScreenOf(s.id, mode, 0, s.monitor);
}

export async function initScreens() {
  await loadScreensConfig();
  for (const s of cfg.screens) await applyScreen(s);
  return cfg;
}

async function operatorMonitor() {
  try {
    const m = await window.__TAURI__.window.getCurrentWindow().currentMonitor();
    if (!m) return null;
    return {
      x: m.position.x,
      y: m.position.y,
      w: m.size.width,
      h: m.size.height,
    };
  } catch {
    return null;
  }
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

const shownMap = {};

const isShownScreen = (s) =>
  s.id === "audience"
    ? document.getElementById("tb-audience")?.getAttribute("aria-pressed") ===
      "true"
    : !!shownMap[s.id];

function toggleScreen(s) {
  if (s.id === "audience") {
    document.getElementById("tb-audience")?.click();
  } else if (s.type === "output") {
    shownMap[s.id] = !shownMap[s.id];
    nativeShowOf(s.id, shownMap[s.id]);
  } else {
    shownMap[s.id] = !shownMap[s.id];
    s.__on = shownMap[s.id];
    stageApply(s, shownMap[s.id]);
  }
  setTimeout(
    () => window.dispatchEvent(new CustomEvent("lw-screens-changed")),
    80,
  );
}

export function mountScreensQuick(btn) {
  const pop = h("div", { class: "qs-pop", hidden: true });
  document.body.append(pop);
  let list = [];

  const place = (s) => {
    if (s.mode === "window") return "Jendela uji";
    if (s.mode === "auto") return "Otomatis";
    const m = s.monitor ? findConnected(s.monitor, list) : null;
    return m
      ? `${m.index + 1}: ${m.name || "Monitor"} ${m.w}×${m.h}`
      : "Tidak terhubung";
  };

  function draw() {
    const rows = cfg.screens.map((s) => {
      const on = isShownScreen(s);
      return h(
        "div",
        { class: "qs-row" },
        h("span", { class: "qs-dot" + (on ? " on" : "") }),
        h(
          "div",
          { class: "qs-name" },
          h("b", {}, s.name),
          h("small", {}, place(s)),
        ),
        h(
          "button",
          {
            type: "button",
            class: "qs-btn" + (on ? " on" : ""),
            onclick: () => toggleScreen(s),
          },
          on ? "Sembunyikan" : "Tampilkan",
        ),
      );
    });
    pop.replaceChildren(
      ...rows,
      h(
        "div",
        { class: "qs-foot" },
        h(
          "button",
          { type: "button", class: "qs-btn", onclick: () => nativeIdentify() },
          "Identify",
        ),
        h(
          "button",
          {
            type: "button",
            class: "qs-btn",
            onclick: () => {
              pop.hidden = true;
              window.dispatchEvent(new CustomEvent("lw-open-screens"));
            },
          },
          "Pengaturan…",
        ),
      ),
    );
    const on = cfg.screens.some(isShownScreen);
    btn.setAttribute("aria-pressed", String(on));
  }

  async function open() {
    if (!cfg) await loadScreensConfig();
    pop.hidden = false;
    const r = btn.getBoundingClientRect();
    pop.style.left =
      Math.max(8, Math.min(r.left, window.innerWidth - 360)) + "px";
    pop.style.bottom = window.innerHeight - r.top + 6 + "px";
    draw();
    list = await nativeMonitors();
    draw();
  }

  btn.addEventListener("click", (e) => {
    e.stopPropagation();
    if (pop.hidden) open();
    else pop.hidden = true;
  });
  document.addEventListener("mousedown", (e) => {
    if (!pop.hidden && !pop.contains(e.target) && !btn.contains(e.target))
      pop.hidden = true;
  });
  window.addEventListener("lw-screens-changed", () => {
    if (cfg) draw();
  });
  window.addEventListener("lw-monitors-changed", (e) => {
    list = e.detail || [];
    if (!pop.hidden) draw();
  });
  document.getElementById("tb-audience")?.addEventListener("click", () => {
    setTimeout(() => {
      if (cfg) draw();
    }, 80);
  });
}

const CSS = `
.scr-row button[aria-pressed="true"]{background:#c62828;color:#fff}
`;

export async function mountScreensPanel(root) {
  if (!cfg) await loadScreensConfig();
  if (!document.getElementById("scr-style")) {
    document.head.append(h("style", { id: "scr-style" }, CSS));
  }

  let list = [];
  let operator = null;
  let timerMin = 5;

  const isOperator = (m) =>
    !!operator &&
    m.x === operator.x &&
    m.y === operator.y &&
    m.w === operator.w &&
    m.h === operator.h;

  async function change(s) {
    applyScreen(s);
    await saveScreensConfig();
    render();
  }

  function onMonitor(s, v) {
    if (v === "w") {
      s.mode = "window";
      s.monitor = null;
    } else if (v === "a") {
      s.mode = "auto";
      s.monitor = null;
    } else if (v.startsWith("m:")) {
      const m = list.find((x) => x.index === Number(v.slice(2)));
      if (!m) return;
      s.mode = "monitor";
      s.monitor = toSel(m);
    } else {
      return;
    }
    change(s);
  }

  function monitorOptions(s) {
    const used = new Map();
    for (const o of cfg.screens) {
      if (o.id === s.id || o.mode !== "monitor" || !o.monitor) continue;
      const m = findConnected(o.monitor, list);
      if (m) used.set(m.index, o.name);
    }
    const cur =
      s.mode === "monitor" && s.monitor ? findConnected(s.monitor, list) : null;
    const opts = [];
    if (s.id === "audience") {
      opts.push(
        h(
          "option",
          { value: "a", selected: s.mode === "auto" },
          "Otomatis (monitor non-primary)",
        ),
      );
    }
    opts.push(
      h(
        "option",
        { value: "w", selected: s.mode === "window" },
        "Jendela uji (tidak fullscreen)",
      ),
    );
    if (s.mode === "monitor" && s.monitor && !cur) {
      opts.push(
        h(
          "option",
          { value: "x", selected: true, disabled: true },
          `${s.monitor.name || "Monitor"} (tidak terhubung)`,
        ),
      );
    }
    for (const m of list) {
      const op = isOperator(m);
      const by = used.get(m.index);
      const mine = !!cur && cur.index === m.index;
      const tag = op ? " (Operator)" : by ? ` (dipakai ${by})` : "";
      opts.push(
        h(
          "option",
          {
            value: `m:${m.index}`,
            selected: mine,
            disabled: (op || !!by) && !mine,
          },
          `${m.index + 1}: ${m.name || "Monitor"} ${m.w}×${m.h}${tag}`,
        ),
      );
    }
    return opts;
  }

  const shown = shownMap;
  const isShown = isShownScreen;

  function toggle(s) {
    toggleScreen(s);
    setTimeout(render, 120);
  }

  async function remove(s) {
    const ok = await confirmDialog(`Hapus screen "${s.name}"?`);
    if (!ok) return;
    if (s.type === "output") {
      await nativeShowOf(s.id, false);
      await nativeOwnScene(s.id, false);
    } else {
      stageForget(s.id);
    }
    delete shown[s.id];
    cfg.screens = cfg.screens.filter((x) => x.id !== s.id);
    saveScreensConfig();
    render();
  }

  function add() {
    const n = cfg.screens.length;
    const s = {
      id: `screen-${Date.now().toString(36)}`,
      name: `Screen ${n}`,
      type: "stage",
      host: "local",
      mode: "window",
      monitor: null,
      layout: defaultLayout(),
    };
    cfg.screens.push(s);
    applyScreen(s);
    saveScreensConfig();
    render();
  }

  async function setType(s, type) {
    if (s.type === type) return;
    if (s.type === "stage") await stageForget(s.id);
    else await nativeShowOf(s.id, false);
    shown[s.id] = false;
    s.__on = false;
    s.type = type;
    if (type === "stage")
      s.layout = { ...defaultLayout(), ...(s.layout || {}) };
    await change(s);
  }

  function row(s) {
    const aud = s.id === "audience";
    const on = isShown(s);
    const kids = [
      h("input", {
        type: "text",
        value: s.name,
        onchange: (e) => {
          s.name = e.target.value.trim() || s.name;
          saveScreensConfig();
          render();
        },
      }),
      aud
        ? h("span", { class: "scr-badge" }, "Audience")
        : h(
            "select",
            { onchange: (e) => setType(s, e.target.value) },
            h(
              "option",
              { value: "output", selected: s.type === "output" },
              "Layar jemaat",
            ),
            h(
              "option",
              { value: "stage", selected: s.type === "stage" },
              "Stage",
            ),
          ),
      h(
        "select",
        { onchange: (e) => onMonitor(s, e.target.value) },
        monitorOptions(s),
      ),
      h(
        "button",
        {
          type: "button",
          "aria-pressed": String(on),
          onclick: () => toggle(s),
        },
        on ? "Sembunyikan" : "Tampilkan",
      ),
    ];
    if (!aud) {
      kids.push(
        h(
          "button",
          { type: "button", title: "Hapus screen", onclick: () => remove(s) },
          "Hapus",
        ),
      );
    }
    return h("div", { class: "scr-row" }, kids);
  }

  function card(s) {
    const parts = [row(s)];
    if (s.type === "stage") parts.push(stageOptions(s));
    return h("div", { class: "scr-card" }, parts);
  }

  function render() {
    root.replaceChildren(
      h(
        "div",
        { class: "scr-actions" },
        h(
          "button",
          { type: "button", onclick: () => nativeIdentify() },
          "Identify",
        ),
        h(
          "button",
          { type: "button", onclick: () => refresh() },
          "Segarkan monitor",
        ),
        h("button", { type: "button", onclick: add }, "Tambah screen"),
      ),
      h("div", { class: "scr-list" }, cfg.screens.map(card)),
      timerControls(),
      h(
        "div",
        { class: "scr-hint" },
        "Monitor operator dan monitor yang dipakai screen lain tidak bisa dipilih.",
      ),
    );
  }

  async function refresh() {
    list = await nativeMonitors();
    operator = await operatorMonitor();
    render();
  }

  window.addEventListener("lw-monitors-changed", (e) => {
    list = e.detail || [];
    render();
  });

  render();
  await refresh();

  function stageOptions(s) {
    const set = (patch) => {
      s.layout = { ...s.layout, ...patch };
      saveScreensConfig();
      stageSetLayout(s);
      render();
    };
    const check = (key, text) =>
      h(
        "label",
        {},
        h("input", {
          type: "checkbox",
          checked: s.layout[key] !== false,
          onchange: (e) => set({ [key]: e.target.checked }),
        }),
        " " + text,
      );
    return h(
      "div",
      { class: "scr-stage" },
      h(
        "select",
        { onchange: (e) => set({ preset: e.target.value }) },
        Object.entries(PRESETS).map(([k, p]) =>
          h("option", { value: k, selected: s.layout.preset === k }, p.name),
        ),
      ),
      h(
        "select",
        { onchange: (e) => set({ scale: Number(e.target.value) }) },
        [0.8, 1, 1.3, 1.6].map((v) =>
          h(
            "option",
            { value: v, selected: s.layout.scale === v },
            `Huruf ${Math.round(v * 100)}%`,
          ),
        ),
      ),
      check("clock", "Jam"),
      check("elapsed", "Timer"),
      check("countdown", "Countdown"),
      check("message", "Pesan"),
    );
  }

  function timerControls() {
    return h(
      "div",
      { class: "scr-actions" },
      h("input", {
        type: "number",
        min: "1",
        max: "600",
        value: String(timerMin),
        style: "width:70px",
        onchange: (e) => {
          timerMin = Math.max(1, Number(e.target.value) || 1);
        },
      }),
      h("span", {}, "menit"),
      h(
        "button",
        { type: "button", onclick: () => stageTimerStart(timerMin * 60) },
        "Mulai countdown",
      ),
      h(
        "button",
        { type: "button", onclick: () => stageTimerToggle() },
        "Jeda / Lanjut",
      ),
      h(
        "button",
        { type: "button", onclick: () => stageTimerClear() },
        "Hapus timer",
      ),
    );
  }
}
