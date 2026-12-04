import { loadOutput, saveOutput } from "../../shared/output-state.js";
import { buildIpcBench } from "../core/ipc-bench.js";
import { loadDialog } from "../ui/partials.js";
import {
  nativeScreen,
  nativeMonitors,
  getNativeScreen,
} from "../stage/native-bridge.js";

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);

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

  const section = el("div", { id: "ndi-settings" }, el("h3", { text: "NDI" }));
  dlg.insertBefore(section, dlg.querySelector(".cf-btns"));
  section.append(buildIpcBench());
}

initNdi();

initNdi();

export function openSettings() {
  show();
  nativeMonitors().then(renderScreens);
  dlg.showModal();
}
