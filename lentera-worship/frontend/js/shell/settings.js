import { loadOutput, saveOutput } from "../../shared/output-state.js";
import { buildIpcBench } from "../core/ipc-bench.js";
import { loadDialog } from "../ui/partials.js";
import { mountScreensPanel } from "../stage/screens-config.js";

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

async function initNdi() {
  let status;
  try {
    status = await invoke("ndi_status");
  } catch {
    return;
  }
  if (!status || !status.enabled) return;

  document.getElementById("st-tab-ndi").hidden = false;
  document.getElementById("ndi-pane").append(buildIpcBench());
}

initNdi();

export function openSettings() {
  show();
  dlg.showModal();
}

export function initSettingsTabs() {
  const tabs = dlg.querySelectorAll("[data-st-tab]");
  const panes = dlg.querySelectorAll("[data-st-pane]");

  function select(name) {
    tabs.forEach((t) => t.classList.toggle("on", t.dataset.stTab === name));
    panes.forEach((p) => {
      p.hidden = p.dataset.stPane !== name;
    });
    if (name === "screens") mountScreens();
  }

  tabs.forEach((t) =>
    t.addEventListener("click", () => select(t.dataset.stTab)),
  );
  dlg.querySelector("#st-close")?.addEventListener("click", () => dlg.close());
  dlg.addEventListener("click", (e) => {
    if (e.target === dlg) dlg.close();
  });

  window.addEventListener("lw-settings-tab", (e) => select(e.detail));
}

let screensMounted = false;
function mountScreens() {
  if (screensMounted) return;
  screensMounted = true;
  mountScreensPanel(document.getElementById("screens-panel"));
}
