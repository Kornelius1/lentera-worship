import {
  loadBackground,
  onBackgroundChange,
  onBackgroundVisible,
  isBackgroundVisible,
} from "../../shared/background-state.js";
import { loadTransition, onTransition } from "../../shared/transition-state.js";
import { loadOutput } from "../../shared/output-state.js";

const tauri = () => window.__TAURI__;

const state = {
  shown: false,
  fullscreen: false,
  monitor: 0,
  output: null,
  transition: null,
  background: undefined,
  bgVisible: true,
  message: null,
  slide: null,
  preview: null,
};

let chain = Promise.resolve();

const out = (o) => JSON.stringify(o);

function snapshot() {
  const lines = [out({ cmd: "show", on: state.shown })];
  if (state.preview) lines.push(out({ cmd: "preview", ...state.preview }));
  if (state.output) lines.push(out({ cmd: "set_output", ...state.output }));
  if (state.transition)
    lines.push(out({ cmd: "set_transition", ...state.transition }));
  if (state.background !== undefined)
    lines.push(out({ cmd: "set_background", background: state.background }));
  lines.push(out({ cmd: "background_visible", visible: state.bgVisible }));
  if (state.message)
    lines.push(out({ cmd: "set_message", message: state.message }));
  if (state.slide) lines.push(out({ cmd: "set_slide", ...state.slide }));
  lines.push(out({ cmd: "monitor", index: state.monitor }));
  lines.push(out({ cmd: "fullscreen", on: state.fullscreen }));
  return lines;
}

async function run(lines) {
  const invoke = tauri().core.invoke;
  let fresh = false;
  for (const line of lines) {
    const started = await invoke("native_send", { line });
    fresh = fresh || started === true;
  }
  if (fresh) {
    for (const line of snapshot()) await invoke("native_send", { line });
  }
}

function enqueue(lines) {
  chain = chain
    .then(() => run(lines))
    .catch((err) => console.error("native:", err));
  return chain;
}

export function nativeShow(on) {
  state.shown = !!on;
  return enqueue([out({ cmd: "show", on: state.shown })]);
}

export function nativeFullscreen(on) {
  state.fullscreen = !!on;
  return enqueue([out({ cmd: "fullscreen", on: state.fullscreen })]);
}

export function nativeMonitor(index) {
  state.monitor = Number(index) || 0;
  return enqueue([out({ cmd: "monitor", index: state.monitor })]);
}

export function nativeSetSlide(payload) {
  state.slide = {
    width: payload.width,
    height: payload.height,
    layers: payload.layers || [],
  };
  return enqueue([out({ cmd: "set_slide", ...state.slide })]);
}

export async function initNativeBridge() {
  const { event } = tauri();
  state.output = loadOutput();
  state.transition = loadTransition();
  state.background = await loadBackground();
  state.bgVisible = isBackgroundVisible();

  await onBackgroundChange((bg) => {
    state.background = bg;
    enqueue([out({ cmd: "set_background", background: bg })]);
  });
  await onBackgroundVisible((v) => {
    state.bgVisible = v;
    enqueue([out({ cmd: "background_visible", visible: v })]);
  });
  await onTransition((t) => {
    state.transition = t;
    enqueue([out({ cmd: "set_transition", ...t })]);
  });
  await event.listen("output-changed", (e) => {
    state.output = e.payload;
    enqueue([out({ cmd: "set_output", ...e.payload })]);
  });
  await event.listen("message-event", (e) => {
    state.message = e.payload || null;
    enqueue([out({ cmd: "set_message", message: state.message })]);
  });
  await event.listen("player-status", (e) => {
    const line = String(e.payload === undefined ? "" : e.payload);
    if (line.startsWith("error:") || line.startsWith("info:")) {
      console.log("player:", line);
    }
  });
}

export async function nativePreview(on, width = 480, fps = 12) {
  const t = tauri();
  const dir = await t.path.tempDir();
  const path = await t.path.join(dir, "lentera-preview.jpg");
  const o = state.output || { w: 1920, h: 1080 };
  const h = Math.max(2, Math.round((width * o.h) / o.w / 2) * 2);
  state.preview = { on, w: width, h, path, fps };
  await enqueue([out({ cmd: "preview", ...state.preview })]);
  return state.preview;
}
