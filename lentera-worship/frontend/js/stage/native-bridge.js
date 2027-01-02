import {
  loadBackground,
  onBackgroundChange,
  onBackgroundVisible,
  isBackgroundVisible,
} from "../../shared/background-state.js";
import { loadTransition, onTransition } from "../../shared/transition-state.js";
import { loadOutput } from "../../shared/output-state.js";

const tauri = () => window.__TAURI__;
const SCREEN_KEY = "lw-audience-screen";

function loadScreen() {
  try {
    const s = JSON.parse(localStorage.getItem(SCREEN_KEY));
    if (s && ["auto", "monitor", "window"].includes(s.mode)) {
      return {
        mode: s.mode,
        index: Number(s.index) || 0,
        monitor: s.monitor || null,
      };
    }
  } catch {}
  return { mode: "auto", index: 0, monitor: null };
}

let monitors = [];
const waiters = [];

const SPOUT_KEY = "lw-spout";
const NDI_OUT_KEY = "lw-ndi-out";

function loadSpout() {
  try {
    const s = JSON.parse(localStorage.getItem(SPOUT_KEY));
    if (s) {
      return {
        on: !!s.on,
        instant: !!s.instant,
        lowerThird: !!s.lowerThird,
        layers: Array.isArray(s.layers) ? s.layers : [],
        fps: Math.min(1000, Math.max(1, Number(s.fps) || 30)),
      };
    }
  } catch {}
  return { on: false, layers: ["combined"], fps: 30 };
}

function loadNdiOut() {
  try {
    const s = JSON.parse(localStorage.getItem(NDI_OUT_KEY));
    if (s) {
      return {
        on: !!s.on,
        instant: !!s.instant,
        lowerThird: !!s.lowerThird,
        name: String(s.name || "LenteraWorship"),
        layers: Array.isArray(s.layers) ? s.layers : [],
        fps: Math.min(60, Math.max(1, Number(s.fps) || 30)),
      };
    }
  } catch {}
  return { on: false, name: "Lentera Worship", layers: ["combined"], fps: 30 };
}

const state = {
  shown: false,
  transition: null,
  background: undefined,
  bgVisible: true,
  message: null,
  slide: null,
  preview: null,
  screen: loadScreen(),
  extra: {},
  props: {},
  spout: loadSpout(),
  ndiOut: loadNdiOut(),
};

const own = {};

const ownInit = (id) => {
  const lines = [];
  if (state.output)
    lines.push(out({ cmd: "set_output", screen: id, ...state.output }));
  if (state.transition)
    lines.push(out({ cmd: "set_transition", screen: id, ...state.transition }));
  return lines;
};

let chain = Promise.resolve();

const out = (o) => JSON.stringify(o);

const spoutLine = () =>
  out({
    cmd: "spout",
    on: state.spout.on && state.spout.layers.length > 0,
    layers: state.spout.layers,
    fps: state.spout.fps,
    instant: !!state.spout.instant,
    lower_third: !!state.spout.lowerThird,
  });

const ndiOutLine = () =>
  out({
    cmd: "ndi_out",
    on: state.ndiOut.on && state.ndiOut.layers.length > 0,
    name: state.ndiOut.name,
    layers: state.ndiOut.layers,
    fps: state.ndiOut.fps,
    instant: !!state.ndiOut.instant,
    lower_third: !!state.spout.lowerThird,
  });

function snapshot() {
  const ownLines = [];
  for (const id of Object.keys(own)) {
    ownLines.push(
      out({ cmd: "scene_own", screen: id, on: true }),
      ...ownInit(id),
    );
  }
  const lines = [
    ...ownLines,
    out({ cmd: "screen", ...state.screen }),
    out({ cmd: "show", on: state.shown }),
  ];
  for (const [id, s] of Object.entries(state.extra)) {
    lines.push(
      out({
        cmd: "screen",
        screen: id,
        mode: s.mode,
        index: s.index,
        monitor: s.monitor || null,
      }),
    );
    lines.push(out({ cmd: "show", screen: id, on: !!s.shown }));
  }
  if (state.preview) lines.push(out({ cmd: "preview", ...state.preview }));
  if (state.output) lines.push(out({ cmd: "set_output", ...state.output }));
  if (state.transition)
    lines.push(out({ cmd: "set_transition", ...state.transition }));
  if (state.background !== undefined)
    lines.push(out({ cmd: "set_background", background: state.background }));
  lines.push(out({ cmd: "background_visible", visible: state.bgVisible }));
  for (const [id, p] of Object.entries(state.props)) {
    lines.push(out({ cmd: "set_prop", id, slide: p }));
  }
  if (state.message)
    lines.push(out({ cmd: "set_message", message: state.message }));
  if (state.slide) lines.push(out({ cmd: "set_slide", ...state.slide }));
  if (state.spout.on) lines.push(spoutLine());

  for (const [id, c] of Object.entries(own)) {
    if (c.background !== undefined)
      lines.push(
        out({ cmd: "set_background", screen: id, background: c.background }),
      );
    for (const [pid, p] of Object.entries(c.props))
      lines.push(out({ cmd: "set_prop", screen: id, id: pid, slide: p }));
    if (c.message)
      lines.push(out({ cmd: "set_message", screen: id, message: c.message }));
    if (c.slide) lines.push(out({ cmd: "set_slide", screen: id, ...c.slide }));
  }
  return lines;
}

async function withCam(line) {
  if (!line.includes('"media":"video"')) return line;
  const msg = JSON.parse(line);
  for (const target of [...(msg.layers || []), msg.background]) {
    const input = target?.input;
    if (!input || input.ndi || input.media !== "video" || !input.label)
      continue;
    try {
      input.url = await tauri().core.invoke("cam_start", { name: input.label });
    } catch (err) {
      console.warn("cam_start:", err);
    }
  }
  return JSON.stringify(msg);
}

async function run(lines) {
  const invoke = tauri().core.invoke;
  const send = async (line) =>
    invoke("native_send", { line: await withCam(line) });
  let fresh = false;
  for (const line of lines) {
    const started = await send(line);
    fresh = fresh || started === true;
  }
  if (fresh) {
    for (const line of snapshot()) await send(line);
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

export const getNativeScreen = () => ({ ...state.screen });

export function nativeScreen(mode, index = 0, monitor = null) {
  state.screen = { mode, index: Number(index) || 0, monitor };
  try {
    localStorage.setItem(SCREEN_KEY, JSON.stringify(state.screen));
  } catch {}
  return enqueue([out({ cmd: "screen", ...state.screen })]);
}

export function nativeMonitors() {
  return new Promise((resolve) => {
    waiters.push(resolve);
    enqueue([out({ cmd: "list_monitors" })]);
    setTimeout(() => {
      const i = waiters.indexOf(resolve);
      if (i >= 0) {
        waiters.splice(i, 1);
        resolve(monitors);
      }
    }, 3000);
  });
}

export const getSpoutConfig = () => ({
  ...state.spout,
  layers: [...state.spout.layers],
});

export function nativeSpout(cfg) {
  state.spout = {
    on: !!cfg.on,
    instant: !!cfg.instant,
    lowerThird: !!cfg.lowerThird,
    layers: [...cfg.layers],
    fps: Number(cfg.fps) || 30,
  };
  try {
    localStorage.setItem(SPOUT_KEY, JSON.stringify(state.spout));
  } catch {}
  return enqueue([spoutLine()]);
}

export const getNdiOutConfig = () => ({
  ...state.ndiOut,
  layers: [...state.ndiOut.layers],
});

export function nativeNdiOut(cfg) {
  state.ndiOut = {
    on: !!cfg.on,
    instant: !!cfg.on,
    lowerThird: !!cfg.lowerThird,
    name: String(cfg.name || "LenteraWorship"),
    layers: [...cfg.layers],
    fps: Number(cfg.fps) || 30,
  };
  try {
    localStorage.setItem(NDI_OUT_KEY, JSON.stringify(state.ndiOut));
  } catch {}
  return enqueue([ndiOutLine()]);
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
    if (line.startsWith("monitors_changed: ")) {
      try {
        monitors = JSON.parse(line.slice(18));
      } catch {
        monitors = [];
      }
      window.dispatchEvent(
        new CustomEvent("lw-monitors-changed", { detail: monitors }),
      );
      return;
    }
    if (line.startsWith("monitors: ")) {
      try {
        monitors = JSON.parse(line.slice(10));
      } catch {
        monitors = [];
      }
      waiters.splice(0).forEach((r) => r(monitors));
      return;
    }
    if (line.startsWith("error:") || line.startsWith("info:")) {
      console.log("player:", line);
    }
  });
  if (state.spout.on) enqueue([spoutLine()]);
  if (state.ndiOut.on) enqueue([ndiOutLine()]);
  window.__lw = {
    nativeScreenOf,
    nativeShowOf,
    nativeIdentify,
    nativeOwnScene,
    nativeSetSlideOf,
    nativeSetBackgroundOf,
  };
}

export async function nativeIdentify() {
  const list = await nativeMonitors();
  const items = list.map((m) => ({ index: m.index, x: m.x, y: m.y }));
  return tauri().core.invoke("screens_identify", { items });
}

export function nativeScreenOf(id, mode, index = 0, monitor = null) {
  const prev = state.extra[id] || { shown: false };
  state.extra[id] = { ...prev, mode, index: Number(index) || 0, monitor };
  return enqueue([
    out({
      cmd: "screen",
      screen: id,
      mode,
      index: state.extra[id].index,
      monitor,
    }),
  ]);
}

export function nativeShowOf(id, on) {
  const prev = state.extra[id] || { mode: "window", index: 0 };
  state.extra[id] = { ...prev, shown: !!on };
  return enqueue([out({ cmd: "show", screen: id, on: !!on })]);
}

export async function nativePreview(on, width = 384, fps = 10) {
  const t = tauri();
  const dir = await t.path.appCacheDir();
  const path = await t.path.join(dir, "lentera-preview.jpg");
  const o = state.output || { w: 1920, h: 1080 };
  const h = Math.max(2, Math.round((width * o.h) / o.w / 2) * 2);
  state.preview = { on, w: width, h, path, fps };
  await enqueue([out({ cmd: "preview", ...state.preview })]);
  return state.preview;
}

export function nativeTestClip(path, mode) {
  const slide = out({
    cmd: "set_slide",
    width: 1920,
    height: 1080,
    layers: [
      {
        kind: "video",
        path,
        status: "OK",
        alpha_mode: mode === 0 || mode === 1 ? mode : null,
        scale: "SCALE_BEHAVIOR_FILL",
        rect: { x: 0, y: 0, w: 100, h: 100 },
        z: 0,
      },
    ],
  });
  return enqueue([out({ cmd: "show", on: true }), slide]);
}

export function nativeRestore() {
  const slide = state.slide
    ? out({ cmd: "set_slide", ...state.slide })
    : out({ cmd: "blank" });
  return enqueue([out({ cmd: "show", on: state.shown }), slide]);
}

export function nativeTransport(action, value = 0) {
  return enqueue([out({ cmd: "transport", action, value })]);
}

export function nativeSetSlide(payload) {
  state.slide = {
    width: payload.width,
    height: payload.height,
    layers: payload.layers || [],
  };
  return enqueue([out({ cmd: "set_slide", ...state.slide })]);
}

export function nativeSetProp(id, slide) {
  if (slide) {
    state.props[id] = {
      width: slide.width,
      height: slide.height,
      layers: slide.layers,
    };
  } else {
    delete state.props[id];
  }
  return enqueue([
    out({ cmd: "set_prop", id, slide: slide ? state.props[id] : null }),
  ]);
}

export function nativeClearProps() {
  state.props = {};
  return enqueue([out({ cmd: "clear_props" })]);
}

export function nativeOwnScene(id, on) {
  if (on)
    own[id] ??= {
      slide: null,
      background: undefined,
      message: null,
      props: {},
    };
  else delete own[id];
  const lines = [out({ cmd: "scene_own", screen: id, on: !!on })];
  if (on) lines.push(...ownInit(id));
  return enqueue(lines);
}

export function nativeSetSlideOf(id, payload) {
  const c = own[id];
  if (!c) return Promise.resolve();
  c.slide = {
    width: payload.width,
    height: payload.height,
    layers: payload.layers || [],
  };
  return enqueue([out({ cmd: "set_slide", screen: id, ...c.slide })]);
}

export function nativeSetBackgroundOf(id, bg) {
  const c = own[id];
  if (!c) return Promise.resolve();
  c.background = bg;
  return enqueue([out({ cmd: "set_background", screen: id, background: bg })]);
}

export function nativeSetMessageOf(id, message) {
  const c = own[id];
  if (!c) return Promise.resolve();
  c.message = message || null;
  return enqueue([out({ cmd: "set_message", screen: id, message: c.message })]);
}

export function nativeSetPropOf(id, propId, slide) {
  const c = own[id];
  if (!c) return Promise.resolve();
  if (slide) {
    c.props[propId] = {
      width: slide.width,
      height: slide.height,
      layers: slide.layers,
    };
  } else {
    delete c.props[propId];
  }
  return enqueue([
    out({
      cmd: "set_prop",
      screen: id,
      id: propId,
      slide: slide ? c.props[propId] : null,
    }),
  ]);
}

export function nativeClearPropsOf(id) {
  const c = own[id];
  if (!c) return Promise.resolve();
  c.props = {};
  return enqueue([out({ cmd: "clear_props", screen: id })]);
}

export const getPropSlides = () => Object.values(state.props);

export function nativeBuildStep() {
  return enqueue([out({ cmd: "build_step" })]);
}

export function nativeAudienceLook(cfg) {
  return enqueue([
    out({
      cmd: "audience_look",
      bits: cfg.bits,
      instant: !!cfg.instant,
      lower_third: !!cfg.lowerThird,
    }),
  ]);
}
