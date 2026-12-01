import { loadOutput, saveOutput } from "../../shared/output-state.js";
import { buildIpcBench } from "../core/ipc-bench.js";
import { loadDialog } from "../ui/partials.js";
import {
  nativeScreen,
  nativeMonitors,
  getNativeScreen,
} from "../stage/native-bridge.js";

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const listen = (ev, cb) => window.__TAURI__.event.listen(ev, cb);

const dlg = await loadDialog("settings-dlg", "partials/settings-dlg.html");
const preset = document.getElementById("out-preset");
const custom = document.getElementById("out-custom");
const ow = document.getElementById("out-w");
const oh = document.getElementById("out-h");
const save = document.getElementById("out-save");

function show() {
  const o = loadOutput();
  const v = `${o.w}x${o.h}`;
  const known = [...preset.options].some((x) => x.value === v);
  preset.value = known ? v : "custom";
  custom.hidden = known;
  ow.value = o.w;
  oh.value = o.h;
}

preset.addEventListener("change", () => {
  custom.hidden = preset.value !== "custom";
  if (preset.value !== "custom") {
    const [w, h] = preset.value.split("x").map(Number);
    ow.value = w;
    oh.value = h;
  }
});

save.addEventListener("click", async () => {
  const w = parseInt(ow.value),
    h = parseInt(oh.value);
  if (!(w >= 320 && h >= 240)) {
    custom.hidden = false;
    ow.focus();
    return;
  }
  await saveOutput({ w, h });
  dlg.close();
});

const applyCustom = () => {
  const w = parseInt(ow.value),
    h = parseInt(oh.value);
  if (w >= 320 && h >= 240) saveOutput({ w, h });
};
ow.addEventListener("change", applyCustom);
oh.addEventListener("change", applyCustom);

const NDI_KEY = "lw-ndi";
const FPS_CHOICES = [
  [0, "Auto (follow source, up to 60)"],
  [24, "24 fps"],
  [25, "25 fps"],
  [30, "30 fps"],
  [50, "50 fps"],
  [60, "60 fps"],
];
const normFps = (v) =>
  FPS_CHOICES.some(([n]) => n === Number(v)) ? Number(v) : 0;

function loadNdi() {
  try {
    const o = JSON.parse(localStorage.getItem(NDI_KEY));
    if (o) return { maxFps: normFps(o.maxFps), stats: !!o.stats };
  } catch {}
  return { maxFps: 0, stats: false };
}

function applyNdi(c) {
  invoke("ndi_set_config", { maxFps: c.maxFps, stats: c.stats }).catch(
    () => {},
  );
}

function saveNdi(patch) {
  const next = { ...loadNdi(), ...patch };
  try {
    localStorage.setItem(NDI_KEY, JSON.stringify(next));
  } catch {}
  applyNdi(next);
  return next;
}

function el(tag, attrs = {}, ...kids) {
  const n = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") n.className = v;
    else if (k === "text") n.textContent = v;
    else n.setAttribute(k, v);
  }
  n.append(...kids);
  return n;
}

const LEVEL_COLOR = { ok: "#3fb950", warn: "#d29922", bad: "#f85149" };
const LEVEL_LABEL = { ok: "Good", warn: "Tight", bad: "Overloaded" };
const num = (x, d = 1) => String(+Number(x).toFixed(d));

function hintText(s) {
  switch (s.hint) {
    case "encode_over":
      return "Encoding is too slow for this frame rate. Lower the max frame rate or the output resolution.";
    case "dropping":
      return "Frames are being dropped. Lower the max frame rate or close other apps.";
    case "encode_high":
      return "Encoding uses over half of the frame budget. A short spike may cause stutter.";
    default:
      if (s.srcFps - s.targetFps > 1)
        return `Running comfortably. The source is ${num(s.srcFps, 2)} fps, so there is room to raise the max frame rate.`;
      return "Running comfortably.";
  }
}

const screenSel = el("select", { id: "audience-screen" });

function monitorLabel(m) {
  const name = String(m.name || `Display ${m.index + 1}`).replace(
    /^\\\\\.\\/,
    "",
  );
  return `${name}: ${m.w}×${m.h}${m.primary ? " (primary)" : ""}`;
}

function renderScreens(mons) {
  const cur = getNativeScreen();
  screenSel.replaceChildren(
    el("option", {
      value: "auto",
      text: "Automatic (second screen if available)",
    }),
    el("option", { value: "window", text: "Test window" }),
  );
  for (const m of mons) {
    screenSel.append(
      el("option", { value: `monitor:${m.index}`, text: monitorLabel(m) }),
    );
  }
  if (cur.mode === "monitor" && !mons.some((m) => m.index === cur.index)) {
    screenSel.append(
      el("option", {
        value: `monitor:${cur.index}`,
        text: `Screen ${cur.index + 1} (not connected)`,
      }),
    );
  }
  screenSel.value = cur.mode === "monitor" ? `monitor:${cur.index}` : cur.mode;
}

screenSel.addEventListener("change", () => {
  const [mode, idx] = screenSel.value.split(":");
  nativeScreen(mode, Number(idx) || 0);
});

renderScreens([]);

dlg.insertBefore(
  el(
    "div",
    { id: "screen-settings" },
    el("h3", { text: "Audience screen" }),
    el("label", { class: "row" }, el("span", { text: "Show on" }), screenSel),
    el("small", {
      class: "muted",
      text: "Applies immediately. In the audience window, F11 toggles full screen and Esc leaves it.",
    }),
  ),
  dlg.querySelector(".cf-btns"),
);

async function initNdi() {
  let status;
  try {
    status = await invoke("ndi_status");
  } catch {
    return;
  }
  if (!status || !status.enabled) return;

  const cfg = loadNdi();
  applyNdi(cfg);

  const sel = el("select", { id: "ndi-max-fps" });
  for (const [n, label] of FPS_CHOICES)
    sel.append(el("option", { value: String(n), text: label }));
  sel.value = String(cfg.maxFps);

  const chk = el("input", { type: "checkbox", id: "ndi-stats" });
  chk.checked = cfg.stats;

  const panel = el("div", { id: "ndi-stats-panel" });
  panel.hidden = !cfg.stats;

  const section = el(
    "div",
    { id: "ndi-settings" },
    el("h3", { text: "NDI" }),
    el("label", { class: "row" }, el("span", { text: "Max frame rate" }), sel),
    el("small", {
      class: "muted",
      text: "Applies to NDI inputs only. Video files play at their own frame rate.",
    }),
    el(
      "label",
      { class: "row" },
      el("span", { text: "Performance stats" }),
      chk,
    ),
    panel,
  );

  dlg.insertBefore(section, dlg.querySelector(".cf-btns"));
  section.append(buildIpcBench());

  sel.addEventListener("change", () => saveNdi({ maxFps: Number(sel.value) }));
  chk.addEventListener("change", () => {
    saveNdi({ stats: chk.checked });
    panel.hidden = !chk.checked;
    if (chk.checked) renderStats();
  });

  const rows = new Map();

  function renderStats() {
    const now = Date.now();
    for (const [k, v] of rows) if (now - v.at > 3000) rows.delete(k);

    panel.replaceChildren();
    if (!rows.size) {
      panel.append(
        el("small", {
          class: "muted",
          text: "Waiting for data. Stats appear while an NDI input is on screen.",
        }),
      );
      return;
    }

    for (const { s } of rows.values()) {
      const color = LEVEL_COLOR[s.level] || LEVEL_COLOR.ok;
      panel.append(
        el(
          "div",
          {
            style: `margin:6px 0;padding:6px 8px;border-left:3px solid ${color}`,
          },
          el("div", {
            style: "font-weight:600",
            text: `${s.source}  ·  ${LEVEL_LABEL[s.level] || ""}`,
          }),
          el("div", {
            text:
              `Source ${s.srcW}×${s.srcH} @ ${num(s.srcFps, 2)} fps  ·  ` +
              `Output ${num(s.outFps)} fps (target ${num(s.targetFps, 2)})`,
          }),
          el("div", {
            text:
              `Encode ${num(s.encodeMs)} ms of ${num(s.budgetMs)} ms budget  ·  ` +
              `Dropped ${s.dropped}/s  ·  ${num(s.mbit)} Mbit/s  ·  ` +
              `${s.fullBandwidth ? "full" : "low"} bandwidth`,
          }),
          el("div", { class: "muted", text: hintText(s) }),
        ),
      );
    }
  }

  await listen("ndi-stats", (e) => {
    rows.set(e.payload.source, { s: e.payload, at: Date.now() });
    if (dlg.open && !panel.hidden) renderStats();
  });

  setInterval(() => {
    if (dlg.open && !panel.hidden) renderStats();
  }, 1000);
}

initNdi();

export function openSettings() {
  show();
  nativeMonitors().then(renderScreens);
  dlg.showModal();
}
