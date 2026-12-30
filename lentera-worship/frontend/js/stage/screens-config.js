import { invoke, confirmDialog } from "../core/tauri.js";
import { runBtn } from "../core/button-feedback.js";
import { buildTimerControls } from "./timer-controls.js";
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

const field = (label, control, cls = "") =>
  h(
    "label",
    { class: `st-field ${cls}`.trim() },
    h("span", {}, label),
    control,
  );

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
    if (s.mode === "window") return "Test window";
    if (s.mode === "auto") return "Automatic";
    const m = s.monitor ? findConnected(s.monitor, list) : null;
    return m
      ? `${m.index + 1}: ${m.name || "Monitor"} ${m.w}×${m.h}`
      : "Not connected";
  };

  const timerEl = buildTimerControls("qs-btn");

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
          on ? "Hide" : "Show",
        ),
      );
    });
    pop.replaceChildren(
      ...rows,
      timerEl,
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
          "Settings…",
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

export async function mountScreensPanel(root) {
  if (!cfg) await loadScreensConfig();

  let list = [];
  let operator = null;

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
          "Automatic (non-primary monitor)",
        ),
      );
    }
    opts.push(
      h(
        "option",
        { value: "w", selected: s.mode === "window" },
        "Test window (not fullscreen)",
      ),
    );
    if (s.mode === "monitor" && s.monitor && !cur) {
      opts.push(
        h(
          "option",
          { value: "x", selected: true, disabled: true },
          `${s.monitor.name || "Monitor"} (not connected)`,
        ),
      );
    }
    for (const m of list) {
      const op = isOperator(m);
      const by = used.get(m.index);
      const mine = !!cur && cur.index === m.index;
      const tag = op ? " (Operator)" : by ? ` (used by ${by})` : "";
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
    const ok = await confirmDialog(`Delete screen "${s.name}"?`);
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

  function head(s) {
    const aud = s.id === "audience";
    const on = isShown(s);
    const nameInput = h("input", {
      type: "text",
      value: s.name,
      onchange: (e) => {
        s.name = e.target.value.trim() || s.name;
        saveScreensConfig();
        render();
      },
    });
    const typeCtl = aud
      ? h("span", { class: "scr-badge" }, "Audience")
      : h(
          "select",
          { onchange: (e) => setType(s, e.target.value) },
          h(
            "option",
            { value: "output", selected: s.type === "output" },
            "Congregation screen",
          ),
          h(
            "option",
            { value: "stage", selected: s.type === "stage" },
            "Stage",
          ),
        );
    const monitorSel = h(
      "select",
      { onchange: (e) => onMonitor(s, e.target.value) },
      monitorOptions(s),
    );
    const buttons = [
      h(
        "button",
        {
          type: "button",
          "aria-pressed": String(on),
          onclick: () => toggle(s),
        },
        on ? "Hide" : "Show",
      ),
    ];
    if (!aud) {
      buttons.push(
        h(
          "button",
          { type: "button", title: "Delete screen", onclick: () => remove(s) },
          "Delete",
        ),
      );
    }
    return h(
      "div",
      { class: "scr-head" },
      field("Name", nameInput, "grow"),
      field("Type", typeCtl, "scr-type"),
      field("Display", monitorSel, "grow wide"),
      h("div", { class: "scr-btns" }, buttons),
    );
  }

  function card(s) {
    const parts = [head(s)];
    if (s.type === "stage") parts.push(stageOptions(s));
    return h("div", { class: "scr-card" }, parts);
  }

  const listEl = h("div", { class: "scr-list" });

  function render() {
    listEl.replaceChildren(...cfg.screens.map(card));
  }

  // function render() {
  //   root.replaceChildren(
  //     h(
  //       "div",
  //       { class: "scr-actions" },
  //       h(
  //         "button",
  //         { type: "button", onclick: () => nativeIdentify() },
  //         "Identify",
  //       ),
  //       h(
  //         "button",
  //         { type: "button", onclick: () => refresh() },
  //         "Refresh monitors",
  //       ),
  //       h(
  //         "button",
  //         { type: "button", class: "scr-add", onclick: add },
  //         "Add screen",
  //       ),
  //     ),
  //     h("div", { class: "scr-list" }, cfg.screens.map(card)),
  //     timerControls(),
  //     h(
  //       "div",
  //       { class: "scr-hint" },
  //       "The operator monitor and monitors used by other screens cannot be selected.",
  //     ),
  //   );
  // }

  async function refresh() {
    list = await nativeMonitors();
    operator = await operatorMonitor();
    render();
  }

  async function fixFullscreen() {
    for (const s of cfg.screens) await applyScreen(s);
  }

  window.addEventListener("lw-monitors-changed", (e) => {
    list = e.detail || [];
    render();
  });

  render();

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
        {
          type: "button",
          onclick: (e) => runBtn(e.currentTarget, refresh, "Updated"),
        },
        "Refresh monitors",
      ),
      h(
        "button",
        {
          type: "button",
          title: "Use this if a display doesn't fill the screen",
          onclick: (e) => runBtn(e.currentTarget, fixFullscreen, "Done"),
        },
        "Restore fullscreen",
      ),
      h(
        "button",
        { type: "button", class: "primary scr-add", onclick: add },
        "Add screen",
      ),
    ),
    listEl,
    h(
      "div",
      { class: "scr-hint" },
      "The operator monitor and monitors used by other screens cannot be selected.",
    ),
  );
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
        { class: "st-check" },
        h("input", {
          type: "checkbox",
          checked: s.layout[key] !== false,
          onchange: (e) => set({ [key]: e.target.checked }),
        }),
        h("span", {}, text),
      );
    const presetSel = h(
      "select",
      { onchange: (e) => set({ preset: e.target.value }) },
      Object.entries(PRESETS).map(([k, p]) =>
        h("option", { value: k, selected: s.layout.preset === k }, p.name),
      ),
    );
    const scaleSel = h(
      "select",
      { onchange: (e) => set({ scale: Number(e.target.value) }) },
      [0.8, 1, 1.3, 1.6].map((v) =>
        h(
          "option",
          { value: v, selected: s.layout.scale === v },
          `${Math.round(v * 100)}%`,
        ),
      ),
    );
    return h(
      "div",
      { class: "scr-stage" },
      field("Layout", presetSel),
      field("Font size", scaleSel),
      h(
        "div",
        { class: "scr-checks" },
        check("clock", "Clock"),
        check("elapsed", "Timer"),
        check("countdown", "Countdown"),
        check("message", "Message"),
      ),
    );
  }
}
