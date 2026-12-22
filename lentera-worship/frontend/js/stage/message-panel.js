import { $, setStatus } from "../core/utils.js";
import { emit } from "../core/bus.js";
import * as Msg from "./message-state.js";

const KEY = "pc.msg.quick";
const SEED = [
  {
    id: "s1",
    text: "Would the owner of the vehicle blocking the exit please move it as soon as possible.",
  },
  {
    id: "s2",
    text: "A vehicle key has been found. Please contact the information desk.",
  },
  {
    id: "s3",
    text: "A vehicle key has been lost. If found, please contact the staff. Thank you.",
  },
];
const MODES = [
  ["ticker", "Running text"],
  ["banner", "Banner"],
  ["lower", "Lower third"],
  ["card", "Corner card"],
  ["full", "Full screen"],
];

let refreshQuick = null;
const FIELDS = ["text", "mode", "pos", "size", "speed", "color", "bg"];
export const exportMessages = () => ({
  quick: quick.map((q) => ({ ...q })),
  draft: readStyle ? readStyle() : null,
  auto: readAuto ? readAuto() : 0,
});

export function importMessages(data) {
  if (!data || !Array.isArray(data.quick)) return;
  quick = data.quick.map((q) => ({ ...q }));
  saveQuick();
  refreshQuick?.();
  if (!data.draft || !$("mg-text")) return;
  for (const key of FIELDS) {
    if (data.draft[key] != null) $(`mg-${key}`).value = data.draft[key];
  }
  $("mg-auto").value = data.auto || 0;
  $("mg-mode").dispatchEvent(new Event("input", { bubbles: true }));
}

let quick = [];
function loadQuick() {
  try {
    const v = JSON.parse(localStorage.getItem(KEY));
    quick = Array.isArray(v) ? v : SEED.slice();
  } catch {
    quick = SEED.slice();
  }
}

function saveQuick() {
  try {
    localStorage.setItem(KEY, JSON.stringify(quick));
  } catch {}
  quickListeners.forEach((f) => f());
  emit("message-changed");
}

let readStyle = null;
let readAuto = null;
const quickListeners = [];

export const onQuickChange = (f) => quickListeners.push(f);
export const quickMessages = () => quick.map((q) => q.text);
export function showQuick(i) {
  const q = quick[i];
  if (!q || !readStyle) return undefined;
  return Msg.showMessage({ ...readStyle(), text: q.text }, readAuto());
}
export function showWithPanelStyle(text) {
  if (!readStyle) return undefined;
  return Msg.showMessage({ ...readStyle(), text }, readAuto());
}

export function initMessagePanel() {
  const body = $("msg-body");
  if (!body) return;
  const D = Msg.DEFAULTS;
  body.innerHTML = `
    <textarea id="mg-text" placeholder="Type an announcement…"></textarea>
    <div class="mg-grid">
      <label for="mg-mode">Style</label>
      <select id="mg-mode">${MODES.map(([v, l]) => `<option value="${v}">${l}</option>`).join("")}</select>
      <label for="mg-pos" data-for="ticker banner">Position</label>
      <select id="mg-pos" data-for="ticker banner"><option value="bottom">Bottom</option><option value="top">Top</option></select>
      <label for="mg-size">Size</label>
      <input id="mg-size" type="range" min="3" max="14" step="0.5" value="${D.size}" />
      <label for="mg-speed" data-for="ticker">Speed</label>
      <input id="mg-speed" data-for="ticker" type="range" min="40" max="400" step="10" value="${D.speed}" />
      <label>Color</label>
      <div class="mg-colors">
        <label class="mg-chip">
          <span>Text</span>
          <input id="mg-color" type="color" value="${D.color}" />
        </label>
        <label class="mg-chip">
          <span>Background</span>
          <input id="mg-bg" type="color" value="${D.bg}" />
        </label>
      </div>
      <label for="mg-auto">Auto hide</label>
      <span class="mg-num">
        <span class="mg-unit" aria-hidden="true">s</span>
        <input id="mg-auto" type="number" min="0" max="3600" step="5" value="0" title="Seconds. 0 = stay until hidden manually" />
      </span>
    </div>
    <div class="mg-actions">
      <button id="mg-show" class="primary">Show</button>
      <button id="mg-hide">Hide</button>
    </div>
    <div class="mg-sub"><span>Quick messages</span><button id="mg-save" title="Save the text above as a quick message">+ Save</button></div>
    <div id="mg-quick" class="mg-list"></div>`;

  const f = (id) => $(id);
  const read = () => ({
    text: f("mg-text").value,
    mode: f("mg-mode").value,
    pos: f("mg-pos").value,
    size: Number(f("mg-size").value),
    speed: Number(f("mg-speed").value),
    color: f("mg-color").value,
    bg: f("mg-bg").value,
  });
  const auto = () => Math.max(0, Number(f("mg-auto").value) || 0);
  readStyle = read;
  readAuto = auto;

  function syncVisibility() {
    const mode = f("mg-mode").value;
    body.querySelectorAll("[data-for]").forEach((el) => {
      el.hidden = !el.dataset.for.split(" ").includes(mode);
    });
  }

  const updatePreview = () => {};

  [
    "mg-text",
    "mg-mode",
    "mg-pos",
    "mg-size",
    "mg-speed",
    "mg-color",
    "mg-bg",
  ].forEach((id) =>
    f(id).addEventListener("input", () => {
      syncVisibility();
      updatePreview();
    }),
  );

  function renderQuick() {
    const box = f("mg-quick");
    box.replaceChildren();
    for (const q of quick) {
      const row = document.createElement("div");
      row.className = "mg-item";
      const use = document.createElement("button");
      use.textContent = q.text;
      use.title = "Click: fill the text. Double-click: show immediately.";
      use.onclick = () => {
        f("mg-text").value = q.text;
        updatePreview();
        emit("message-changed");
      };
      use.ondblclick = () => {
        f("mg-text").value = q.text;
        Msg.showMessage(read(), auto());
      };
      const del = document.createElement("button");
      del.textContent = "✕";
      del.title = "Delete";
      del.onclick = () => {
        quick = quick.filter((x) => x.id !== q.id);
        saveQuick();
        renderQuick();
      };
      row.append(use, del);
      box.append(row);
    }
  }

  f("mg-show").onclick = async () => {
    if (!f("mg-text").value.trim()) return f("mg-text").focus();
    try {
      await Msg.showMessage(read(), auto());
    } catch (err) {
      console.error("Failed to show message:", err);
    }
  };
  f("mg-hide").onclick = async () => {
    try {
      await Msg.hideMessage();
    } catch (err) {
      console.error("Failed to hide the message:", err);
    }
  };
  f("mg-save").onclick = () => {
    const t = f("mg-text").value.trim();
    if (!t) return setStatus("Type a message first, then press Save.");
    if (quick.some((x) => x.text === t))
      return setStatus("This message is already saved.");
    quick.push({ id: Date.now().toString(36), text: t });
    saveQuick();
    renderQuick();
    setStatus("Message saved.");
  };
  f("mg-text").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      f("mg-show").click();
    }
    e.stopPropagation(); // jangan memicu shortcut global saat mengetik (mis. B)
  });

  Msg.onMessageChange((m) => body.classList.toggle("live", m.visible));

  refreshQuick = renderQuick;
  body.addEventListener("input", () => emit("message-changed"));

  loadQuick();
  renderQuick();
  syncVisibility();
  updatePreview();
}
