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
const showError = (el) => (err) => {
  el.textContent = String(err?.message ?? err);
};
const onSave = (id, task, status) =>
  $(id).addEventListener("click", (e) =>
    runBtn(e.currentTarget, task, "Saved", showError(status)),
  );

const dlg = await loadDialog(
  "settings-dlg",
  "partials/dialogs/settings-dlg.html",
);

const MIN_W = 320;
const MIN_H = 240;
const MAX = 16384;
const LOCK_KEY = "out-lock-ratio";
const preset = $("out-preset");
const customRow = $("out-custom");
const outW = $("out-w");
const outH = $("out-h");
const outStatus = $("out-status");
const lockBtn = $("out-lock");
let ratio = null;
const companionStatus = $("rc-companion-status");

function clearError() {
  outStatus.textContent = "";
  outW.removeAttribute("aria-invalid");
  outH.removeAttribute("aria-invalid");
}

function setLock(on = localStorage.getItem(LOCK_KEY) === "1") {
  const w = outW.valueAsNumber;
  const h = outH.valueAsNumber;
  ratio = on && w > 0 && h > 0 ? w / h : null;
  lockBtn.setAttribute("aria-pressed", String(ratio !== null));
}

function syncRatio(source) {
  const value = source.valueAsNumber;
  if (ratio === null || !(value > 0)) return;
  if (source === outW) outH.value = Math.round(value / ratio);
  else outW.value = Math.round(value * ratio);
}

function fitRatio(source) {
  const value = source.valueAsNumber;
  if (ratio === null || !(value > 0)) return;
  const [own, other, k] =
    source === outW ? [MIN_W, MIN_H, ratio] : [MIN_H, MIN_W, 1 / ratio];
  const min = Math.max(own, other * k);
  const max = MAX * Math.min(1, k);
  source.value = Math.round(Math.min(max, Math.max(min, value)));
  syncRatio(source);
}

lockBtn.addEventListener("click", () => {
  setLock(ratio === null);
  localStorage.setItem(LOCK_KEY, ratio === null ? "0" : "1");
});

for (const input of [outW, outH]) {
  input.addEventListener("input", () => {
    clearError();
    syncRatio(input);
  });
  input.addEventListener("change", () => fitRatio(input));
}

function showOutput() {
  const { w, h } = loadOutput();
  const value = `${w}x${h}`;
  const known = [...preset.options].some((opt) => opt.value === value);
  clearError();
  preset.value = known ? value : "custom";
  customRow.hidden = known;
  outW.value = w;
  outH.value = h;
  setLock();
}

preset.addEventListener("change", () => {
  const isCustom = preset.value === "custom";
  clearError();
  customRow.hidden = !isCustom;
  if (!isCustom) [outW.value, outH.value] = preset.value.split("x");
  setLock();
});

onSave(
  "out-save",
  async () => {
    const w = parseInt(outW.value, 10);
    const h = parseInt(outH.value, 10);
    clearError();
    const fail = (message, input) => {
      customRow.hidden = false;
      input.setAttribute("aria-invalid", "true");
      input.focus();
      throw new Error(message);
    };
    if (!w) fail("Enter a width", outW);
    if (!h) fail("Enter a height", outH);
    if (w < MIN_W) fail(`Width: at least ${MIN_W}`, outW);
    if (h < MIN_H) fail(`Height: at least ${MIN_H}`, outH);
    if (w > MAX) fail(`Width: up to ${MAX}`, outW);
    if (h > MAX) fail(`Height: up to ${MAX}`, outH);
    await saveOutput({ w, h });
  },
  outStatus,
);

const msgFree = $("rc-msg-free");
msgFree.checked = getRemoteMsgCfg().free;
msgFree.addEventListener("change", () =>
  setRemoteMsgCfg({ free: msgFree.checked }),
);

const LAYERS = ["combined", "background", "foreground", "props", "message"];
const LAYER_RES = [
  ["0", "Full"],
  ["1080", "1080p"],
  ["720", "720p"],
  ["540", "540p"],
  ["360", "360p"],
];

function layerForm(prefix) {
  const box = (id) => dlg.querySelector(`[data-${prefix}-layer="${id}"]`);
  const res = (id) => dlg.querySelector(`[data-${prefix}-res="${id}"]`);
  for (const id of LAYERS) {
    res(id).replaceChildren(...LAYER_RES.map(([v, t]) => new Option(t, v)));
  }
  const on = $(`${prefix}-on`);
  const fps = $(`${prefix}-fps`);
  const instant = $(`${prefix}-instant`);
  const lower = $(`${prefix}-lower`);
  return {
    status: $(`${prefix}-status`),
    fill(cfg) {
      on.checked = cfg.on;
      instant.checked = !!cfg.instant;
      lower.checked = !!cfg.lowerThird;
      fps.value = String(cfg.fps);
      for (const id of LAYERS) {
        const spec = cfg.layers.find((l) => l.split(":")[0] === id);
        box(id).checked = !!spec;
        res(id).value = spec?.split(":")[1] ?? "0";
      }
    },
    read() {
      const layers = LAYERS.filter((id) => box(id).checked).map((id) =>
        res(id).value === "0" ? id : `${id}:${res(id).value}`,
      );
      if (on.checked && layers.length === 0) {
        throw new Error("Select at least one layer.");
      }
      return {
        on: on.checked,
        layers,
        fps: Number(fps.value),
        instant: instant.checked,
        lowerThird: lower.checked,
      };
    },
  };
}

const spout = layerForm("sp");
const ndi = layerForm("nd");
const ndiName = $("nd-name");

function loadNdi() {
  const cfg = getNdiOutConfig();
  ndi.fill(cfg);
  ndiName.value = cfg.name;
}

dlg.addEventListener("close", () => {
  loadNdi();
  spout.fill(getSpoutConfig());
  loadRemoteConfig().catch(showError(remoteStatus));
  for (const el of [
    ndi.status,
    spout.status,
    remoteStatus,
    $("rc-status-midi"),
  ])
    el.textContent = "";
});

onSave(
  "sp-save",
  async () => {
    const cfg = spout.read();
    await nativeSpout(cfg);
    spout.status.textContent = cfg.on ? "Spout enabled." : "Spout disabled.";
  },
  spout.status,
);

onSave(
  "nd-save",
  async () => {
    const cfg = { ...ndi.read(), name: ndiName.value.trim() };
    await nativeNdiOut(cfg);
    ndi.status.textContent = cfg.on
      ? "NDI output enabled."
      : "NDI output disabled.";
  },
  ndi.status,
);

const RC_FIELDS = [
  ["rc-oscin-on", "osc_in_enabled"],
  ["rc-oscin-port", "osc_in_port"],
  ["rc-oscout-on", "osc_out_enabled"],
  ["rc-oscout-host", "osc_out_host"],
  ["rc-oscout-port", "osc_out_port"],
  ["rc-midi-ch", "midi_channel"],
  ["rc-midi-base", "midi_out_base"],
  ["rc-n-next", "note_next"],
  ["rc-n-prev", "note_prev"],
  ["rc-n-clear", "note_clear"],
  ["rc-n-blank", "note_blank"],
  ["rc-n-clearall", "note_clearall"],
  ["rc-oscin-allow", "osc_in_allow"],
  ["rc-n-bg", "note_clear_background"],
  ["rc-n-fg", "note_clear_foreground"],
  ["rc-n-props", "note_clear_props"],
  ["rc-n-msg", "note_clear_message"],
  ["rc-n-slide", "note_slide_goto"],
  ["rc-n-bggoto", "note_bg_goto"],
  ["rc-n-bgnext", "note_bg_next"],
  ["rc-n-bgprev", "note_bg_prev"],
];
const remoteStatus = $("rc-status");
$("rc-midi-ch").replaceChildren(
  ...Array.from({ length: 16 }, (_, i) => new Option(i + 1, i)),
);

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
  for (const [id, key] of RC_FIELDS) {
    const el = $(id);
    if (el.type === "checkbox") el.checked = !!cfg[key];
    else el.value = cfg[key];
  }
}

function readRemoteConfig() {
  const cfg = {
    midi_in_port: $("rc-midi-in").value,
    midi_out_port: $("rc-midi-out").value,
  };
  for (const [id, key] of RC_FIELDS) {
    const el = $(id);
    if (el.type === "checkbox") cfg[key] = el.checked;
    else if (el.type === "text") cfg[key] = el.value.trim();
    else cfg[key] = Number(el.value) || 0;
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
    showError($("remote-url"))(err);
  }
}

$("rc-refresh").addEventListener("click", (e) =>
  runBtn(e.currentTarget, loadRemoteConfig, "Updated", showError(remoteStatus)),
);

$("rc-companion").addEventListener("click", (e) =>
  runBtn(
    e.currentTarget,
    async () => {
      const path = await invoke("remote_companion_export");
      companionStatus.textContent = `Saved to ${path}`;
    },
    "Saved",
    showError(companionStatus),
  ),
);

for (const [button, statusId] of [
  ["rc-save", "rc-status"],
  ["rc-save-midi", "rc-status-midi"],
]) {
  const status = $(statusId);
  onSave(
    button,
    async () => {
      const errors = await invoke("remote_config_set", {
        config: readRemoteConfig(),
      });
      if (errors.length) throw new Error(errors.join(" | "));
      status.textContent = "Saved and applied.";
    },
    status,
  );
}

loadRemoteConfig().catch(showError(remoteStatus));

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
    showError($("remote-url")),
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
  if (name === "spout") spout.fill(getSpoutConfig());
  if (name === "ndi") loadNdi();
}

async function initDevTools() {
  if (!(await invoke("is_dev").catch(() => false))) return;
  $("tab-dev").hidden = false;
  $("dev-pane").append(buildIpcBench());
}

initDevTools().catch(console.error);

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
