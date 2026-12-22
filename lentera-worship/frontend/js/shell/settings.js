import { loadOutput, saveOutput } from "../../shared/output-state.js";
import { buildIpcBench } from "../core/ipc-bench.js";
import { loadDialog } from "../ui/partials.js";
import { mountScreensPanel } from "../stage/screens-config.js";
import { confirmDialog } from "../core/tauri.js";
import {
  getSpoutConfig,
  nativeSpout,
  getNdiOutConfig,
  nativeNdiOut,
} from "../stage/native-bridge.js";
import { runBtn } from "../core/button-feedback.js";
import { buildTimerControls } from "../stage/timer-controls.js";
import { copyButton } from "../ui/copy-button.js";
import { getRemoteMsgCfg, setRemoteMsgCfg } from "../stage/remote.js";

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const $ = (id) => document.getElementById(id);

const dlg = await loadDialog(
  "settings-dlg",
  "partials/dialogs/settings-dlg.html",
);

const MIN_W = 320;
const MIN_H = 240;

const preset = $("out-preset");
const customRow = $("out-custom");
const outW = $("out-w");
const outH = $("out-h");

const msgFree = $("rc-msg-free");
msgFree.checked = getRemoteMsgCfg().free;
msgFree.addEventListener("change", () =>
  setRemoteMsgCfg({ free: msgFree.checked }),
);

function showOutput() {
  const o = loadOutput();
  const value = `${o.w}x${o.h}`;
  const known = [...preset.options].some((opt) => opt.value === value);
  preset.value = known ? value : "custom";
  customRow.hidden = known;
  outW.value = o.w;
  outH.value = o.h;
}

preset.addEventListener("change", () => {
  const isCustom = preset.value === "custom";
  customRow.hidden = !isCustom;
  if (!isCustom) {
    const [w, h] = preset.value.split("x").map(Number);
    outW.value = w;
    outH.value = h;
  }
});

$("out-save").addEventListener("click", (e) =>
  runBtn(
    e.currentTarget,
    async () => {
      const w = parseInt(outW.value, 10);
      const h = parseInt(outH.value, 10);
      if (!(w >= MIN_W && h >= MIN_H)) {
        customRow.hidden = false;
        outW.focus();
        throw new Error(`Minimum ${MIN_W}×${MIN_H}`);
      }
      await saveOutput({ w, h });
    },
    "Saved",
  ),
);

const SPOUT_LAYERS = [
  "combined",
  "background",
  "foreground",
  "props",
  "message",
];
const SPOUT_RES = [
  ["0", "Full"],
  ["1080", "1080p"],
  ["720", "720p"],
  ["540", "540p"],
  ["360", "360p"],
];

const spoutOn = $("sp-on");
const spoutFps = $("sp-fps");
const spoutStatus = $("sp-status");

for (const sel of dlg.querySelectorAll("[data-sp-res]")) {
  sel.replaceChildren(...SPOUT_RES.map(([v, t]) => new Option(t, v)));
}

const layerBox = (id) => dlg.querySelector(`[data-sp-layer="${id}"]`);
const layerRes = (id) => dlg.querySelector(`[data-sp-res="${id}"]`);

function fillSpoutForm(cfg) {
  spoutOn.checked = cfg.on;
  spoutFps.value = String(cfg.fps);
  for (const id of SPOUT_LAYERS) {
    const spec = cfg.layers.find((l) => l.split(":")[0] === id);
    layerBox(id).checked = !!spec;
    layerRes(id).value = spec?.split(":")[1] ?? "0";
  }
}

function readSpoutLayers() {
  return SPOUT_LAYERS.filter((id) => layerBox(id).checked).map((id) => {
    const h = layerRes(id).value;
    return h === "0" ? id : `${id}:${h}`;
  });
}

$("sp-save").addEventListener("click", (e) =>
  runBtn(
    e.currentTarget,
    async () => {
      const on = spoutOn.checked;
      const layers = readSpoutLayers();
      if (on && layers.length === 0) {
        throw new Error("Select at least one layer.");
      }
      await nativeSpout({ on, layers, fps: Number(spoutFps.value) });
      spoutStatus.textContent = on ? "Spout enabled." : "Spout disabled.";
    },
    "Saved",
    (err) => {
      spoutStatus.textContent = String(err?.message ?? err);
    },
  ),
);

const ndiOn = $("nd-on");
const ndiName = $("nd-name");
const ndiFps = $("nd-fps");
const ndiStatus = $("nd-status");

for (const sel of dlg.querySelectorAll("[data-nd-res]")) {
  sel.replaceChildren(...SPOUT_RES.map(([v, t]) => new Option(t, v)));
}

const ndLayerBox = (id) => dlg.querySelector(`[data-nd-layer="${id}"]`);
const ndLayerRes = (id) => dlg.querySelector(`[data-nd-res="${id}"]`);

function readNdiLayers() {
  return SPOUT_LAYERS.filter((id) => ndLayerBox(id).checked).map((id) => {
    const h = ndLayerRes(id).value;
    return h === "0" ? id : `${id}:${h}`;
  });
}

function fillNdiForm(cfg) {
  ndiOn.checked = cfg.on;
  ndiName.value = cfg.name;
  ndiFps.value = String(cfg.fps);
  for (const id of SPOUT_LAYERS) {
    const spec = cfg.layers.find((l) => l.split(":")[0] === id);
    ndLayerBox(id).checked = !!spec;
    ndLayerRes(id).value = spec?.split(":")[1] ?? "0";
  }
}

function loadNdi() {
  fillNdiForm(getNdiOutConfig());
}

ndiOn.closest("dialog")?.addEventListener("close", () => {
  loadNdi();
  ndiStatus.textContent = "";
});

$("nd-save").addEventListener("click", (e) =>
  runBtn(
    e.currentTarget,
    async () => {
      const on = ndiOn.checked;
      const layers = readNdiLayers();
      if (on && layers.length === 0) {
        throw new Error("Select at least one layer.");
      }
      await nativeNdiOut({
        on,
        name: ndiName.value.trim(),
        layers,
        fps: Number(ndiFps.value),
      });
      ndiStatus.textContent = on
        ? "NDI output enabled."
        : "NDI output disabled.";
    },
    "Saved",
    (err) => {
      ndiStatus.textContent = String(err?.message ?? err);
    },
  ),
);

const RC_FIELDS = [
  ["rc-oscin-on", "osc_in_enabled", "bool"],
  ["rc-oscin-port", "osc_in_port", "num"],
  ["rc-oscout-on", "osc_out_enabled", "bool"],
  ["rc-oscout-host", "osc_out_host", "str"],
  ["rc-oscout-port", "osc_out_port", "num"],
  ["rc-midi-ch", "midi_channel", "num"],
  ["rc-midi-base", "midi_out_base", "num"],
  ["rc-n-next", "note_next", "num"],
  ["rc-n-prev", "note_prev", "num"],
  ["rc-n-clear", "note_clear", "num"],
  ["rc-n-blank", "note_blank", "num"],
  ["rc-n-clearall", "note_clearall", "num"],
];

const remoteStatus = $("rc-status");

function fillPorts(id, names, current) {
  const sel = $(id);
  const list =
    current && !names.includes(current) ? [...names, current] : names;
  sel.replaceChildren(
    new Option("(none)", ""),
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
    const el = $(id);
    if (type === "bool") el.checked = !!cfg[key];
    else el.value = cfg[key];
  }
}

function readRemoteConfig() {
  const cfg = {
    midi_in_port: $("rc-midi-in").value,
    midi_out_port: $("rc-midi-out").value,
  };
  for (const [id, key, type] of RC_FIELDS) {
    const el = $(id);
    if (type === "bool") cfg[key] = el.checked;
    else if (type === "num") cfg[key] = Number(el.value) || 0;
    else cfg[key] = el.value.trim();
  }
  return cfg;
}

let remoteInfo = null;
function showRemoteInfo(info) {
  remoteInfo = info;
  $("remote-qr").innerHTML = info.qr;
  $("remote-url").textContent = info.address;
  $("remote-pin").textContent = info.pin;
}

$("remote-url-copy").append(
  copyButton(() => remoteInfo?.address, "Copy address"),
);
$("remote-pin-copy").append(copyButton(() => remoteInfo?.pin, "Copy PIN"));

async function refreshRemote() {
  try {
    showRemoteInfo(await invoke("remote_web_info"));
  } catch (err) {
    $("remote-url").textContent = String(err);
  }
  loadRemoteConfig().catch((e) => (remoteStatus.textContent = String(e)));
}

$("rc-refresh").addEventListener("click", (e) =>
  runBtn(e.currentTarget, loadRemoteConfig, "Updated", (err) => {
    remoteStatus.textContent = String(err?.message ?? err);
  }),
);

$("rc-save").addEventListener("click", (e) =>
  runBtn(
    e.currentTarget,
    async () => {
      const errors = await invoke("remote_config_set", {
        config: readRemoteConfig(),
      });
      if (errors.length) throw new Error(errors.join(" | "));
      remoteStatus.textContent = "Saved and applied.";
    },
    "Saved",
    (err) => {
      remoteStatus.textContent = String(err?.message ?? err);
    },
  ),
);

$("remote-reset").addEventListener("click", async (e) => {
  const btn = e.currentTarget;
  const ok = await confirmDialog(
    "Reset PIN? All connected remotes will be disconnected.",
  );
  if (!ok) return;
  runBtn(
    btn,
    async () => showRemoteInfo(await invoke("remote_web_reset")),
    "PIN reset",
    (err) => {
      $("remote-url").textContent = String(err?.message ?? err);
    },
  );
});

const tabs = [...dlg.querySelectorAll("[data-st-tab]")];
const panes = [...dlg.querySelectorAll("[data-st-pane]")];

let screensMounted = false;
function mountScreens() {
  if (screensMounted) return;
  screensMounted = true;
  mountScreensPanel($("screens-panel"));
  $("timer-panel").append(buildTimerControls("cf-btn"));
}

function selectTab(name) {
  tabs.forEach((t) => {
    const active = t.dataset.stTab === name;
    t.classList.toggle("on", active);
    t.setAttribute("aria-selected", String(active));
    t.tabIndex = active ? 0 : -1;
  });
  panes.forEach((p) => {
    p.hidden = p.dataset.stPane !== name;
  });
  if (name === "screens") mountScreens();
  if (name === "remote") refreshRemote();
  if (name === "spout") fillSpoutForm(getSpoutConfig());
  if (name === "ndi") loadNdi();
}
async function initDevTools() {
  let dev = false;
  try {
    dev = await invoke("is_dev");
  } catch {
    return;
  }
  if (!dev) return;
  $("tab-dev").hidden = false;
  $("dev-pane").append(buildIpcBench());
}

initDevTools();

export function openSettings() {
  showOutput();
  dlg.showModal();
}

export function initSettingsTabs() {
  tabs.forEach((t) =>
    t.addEventListener("click", () => selectTab(t.dataset.stTab)),
  );
  $("st-close").addEventListener("click", () => dlg.close());
  dlg.addEventListener("click", (e) => {
    if (e.target === dlg) dlg.close();
  });
  window.addEventListener("lw-settings-tab", (e) => selectTab(e.detail));
  window.addEventListener("lw-open-screens", () => {
    openSettings();
    selectTab("screens");
  });
}
