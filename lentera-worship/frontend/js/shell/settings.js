import { loadOutput, saveOutput } from "../../shared/output-state.js";
import { buildIpcBench } from "../core/ipc-bench.js";
import { loadDialog } from "../ui/partials.js";
import { mountScreensPanel } from "../stage/screens-config.js";
import { confirmDialog } from "../core/tauri.js";
import { getSpoutConfig, nativeSpout } from "../stage/native-bridge.js";

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);

const dlg = await loadDialog(
  "settings-dlg",
  "partials/dialogs/settings-dlg.html",
);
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
    if (name === "remote") mountRemote();
    if (name === "spout") mountSpout();
  }

  tabs.forEach((t) =>
    t.addEventListener("click", () => select(t.dataset.stTab)),
  );
  dlg.querySelector("#st-close")?.addEventListener("click", () => dlg.close());
  dlg.addEventListener("click", (e) => {
    if (e.target === dlg) dlg.close();
  });

  window.addEventListener("lw-settings-tab", (e) => select(e.detail));
  window.addEventListener("lw-open-screens", () => {
    openSettings();
    select("screens");
  });
}

let screensMounted = false;
function mountScreens() {
  if (screensMounted) return;
  screensMounted = true;
  mountScreensPanel(document.getElementById("screens-panel"));
}

let spoutMounted = false;
function mountSpout() {
  if (spoutMounted) return;
  spoutMounted = true;
  const cfg = getSpoutConfig();
  const on = document.getElementById("sp-on");
  const fps = document.getElementById("sp-fps");
  const status = document.getElementById("sp-status");
  const boxes = [...dlg.querySelectorAll("[data-sp-layer]")];
  on.checked = cfg.on;
  fps.value = String(cfg.fps);
  boxes.forEach((b) => {
    const id = b.dataset.spLayer;
    const spec = cfg.layers.find((l) => l.split(":")[0] === id);
    b.checked = !!spec;
    const res = dlg.querySelector(`[data-sp-res="${id}"]`);
    res.value = spec && spec.includes(":") ? spec.split(":")[1] : "0";
  });
  document.getElementById("sp-save").addEventListener("click", async () => {
    const layers = boxes
      .filter((b) => b.checked)
      .map((b) => {
        const id = b.dataset.spLayer;
        const h = dlg.querySelector(`[data-sp-res="${id}"]`).value;
        return h === "0" ? id : `${id}:${h}`;
      });
    if (on.checked && layers.length === 0) {
      status.textContent = "Pilih minimal satu layer.";
      return;
    }
    await nativeSpout({ on: on.checked, layers, fps: Number(fps.value) });
    status.textContent = on.checked ? "Spout aktif." : "Spout dimatikan.";
  });
}

function showRemote(info) {
  document.getElementById("remote-qr").innerHTML = info.qr;
  document.getElementById("remote-url").textContent = info.address;
  document.getElementById("remote-pin").textContent = info.pin;
}

let remoteMounted = false;
async function mountRemote() {
  if (remoteMounted) return;
  remoteMounted = true;
  mountRemoteSettings();
  document
    .getElementById("remote-reset")
    .addEventListener("click", async () => {
      const ok = await confirmDialog(
        "Reset PIN? Semua remote yang sedang tersambung akan terputus.",
      );
      if (!ok) return;
      try {
        showRemote(await invoke("remote_web_reset"));
      } catch (err) {
        document.getElementById("remote-url").textContent = String(err);
      }
    });
  try {
    showRemote(await invoke("remote_web_info"));
  } catch (err) {
    document.getElementById("remote-url").textContent = String(err);
  }
}

const RC_FIELDS = [
  ["rc-oscin-on", "osc_in_enabled", "bool"],
  ["rc-oscin-port", "osc_in_port", "num"],
  ["rc-oscout-on", "osc_out_enabled", "bool"],
  ["rc-oscout-host", "osc_out_host", "str"],
  ["rc-oscout-port", "osc_out_port", "num"],
  ["rc-midi-in", "midi_in_port", "str"],
  ["rc-midi-out", "midi_out_port", "str"],
  ["rc-midi-ch", "midi_channel", "num"],
  ["rc-midi-base", "midi_out_base", "num"],
  ["rc-n-next", "note_next", "num"],
  ["rc-n-prev", "note_prev", "num"],
  ["rc-n-clear", "note_clear", "num"],
  ["rc-n-blank", "note_blank", "num"],
  ["rc-n-clearall", "note_clearall", "num"],
];

function fillPorts(id, names, current) {
  const sel = document.getElementById(id);
  const list =
    current && !names.includes(current) ? [...names, current] : names;
  sel.replaceChildren(
    new Option("(tidak dipakai)", ""),
    ...list.map((n) => new Option(n, n)),
  );
  sel.value = current || "";
}

async function loadRemoteConfig() {
  const cfg = await invoke("remote_config_get");
  const ports = await invoke("remote_midi_ports");
  fillPorts("rc-midi-in", ports.inputs, cfg.midi_in_port);
  fillPorts("rc-midi-out", ports.outputs, cfg.midi_out_port);
  for (const [id, key, type] of RC_FIELDS) {
    const el = document.getElementById(id);
    if (id === "rc-midi-in" || id === "rc-midi-out") continue;
    if (type === "bool") el.checked = !!cfg[key];
    else el.value = cfg[key];
  }
}

function readRemoteConfig() {
  const cfg = {};
  for (const [id, key, type] of RC_FIELDS) {
    const el = document.getElementById(id);
    if (type === "bool") cfg[key] = el.checked;
    else if (type === "num") cfg[key] = Number(el.value) || 0;
    else cfg[key] = el.value.trim();
  }
  return cfg;
}

function mountRemoteSettings() {
  const status = document.getElementById("rc-status");
  document.getElementById("rc-refresh").addEventListener("click", () => {
    loadRemoteConfig().catch((e) => (status.textContent = String(e)));
  });
  document.getElementById("rc-save").addEventListener("click", async () => {
    try {
      const errors = await invoke("remote_config_set", {
        config: readRemoteConfig(),
      });
      status.textContent = errors.length
        ? errors.join(" | ")
        : "Tersimpan dan diterapkan.";
    } catch (e) {
      status.textContent = String(e);
    }
  });
  loadRemoteConfig().catch((e) => (status.textContent = String(e)));
}
