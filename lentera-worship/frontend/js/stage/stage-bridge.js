import { invoke, emitEvent, listen } from "../core/tauri.js";
import { nativeMonitors } from "./native-bridge.js";
import { resolveLayout } from "./stage-layouts.js";

const layouts = new Map();

const wanted = new Map();
let last = null;
let timer = null;

const timerSubs = new Set();

function setTimer(t) {
  timer = t;
  timerSubs.forEach((fn) => fn(timer));
  return emitEvent("stage-timer", timer);
}

export const getStageTimer = () => timer;

export function onStageTimer(fn) {
  timerSubs.add(fn);
  return () => timerSubs.delete(fn);
}

export function stageTimerStart(sec) {
  return setTimer({
    running: true,
    endAt: Date.now() + sec * 1000,
    left: sec * 1000,
  });
}

export function stageTimerToggle() {
  if (!timer) return Promise.resolve();
  if (timer.running) {
    return setTimer({
      running: false,
      endAt: 0,
      left: Math.max(0, timer.endAt - Date.now()),
    });
  }
  return setTimer({
    running: true,
    endAt: Date.now() + timer.left,
    left: timer.left,
  });
}

export function stageTimerClear() {
  return setTimer(null);
}

export function stageSetLayout(s) {
  layouts.set(s.id, s.layout);
  return emitEvent("stage-layout", {
    id: s.id,
    layout: resolveLayout(s.layout),
  });
}

export function findConnected(sel, list) {
  const exact = list.find(
    (m) =>
      m.name === sel.name &&
      m.x === sel.x &&
      m.y === sel.y &&
      m.w === sel.w &&
      m.h === sel.h,
  );
  if (exact) return exact;
  const same = list.filter(
    (m) => m.name === sel.name && m.w === sel.w && m.h === sel.h,
  );
  return same.length === 1 ? same[0] : null;
}

async function sync(id) {
  const w = wanted.get(id);
  if (!w || !w.on) {
    await invoke("stage_hide", { id });
    return;
  }
  if (w.mode === "monitor" && w.monitor) {
    const m = findConnected(w.monitor, await nativeMonitors());
    if (!m) {
      await invoke("stage_hide", { id });
      return;
    }
    await invoke("stage_show", {
      id,
      rect: { x: m.x, y: m.y, w: m.w, h: m.h },
    });
  } else {
    await invoke("stage_show", { id, rect: null });
  }
}

export function stageApply(s, on) {
  layouts.set(s.id, s.layout);
  wanted.set(s.id, { on, mode: s.mode, monitor: s.monitor });
  return sync(s.id);
}

export function stageForget(id) {
  wanted.delete(id);
  return invoke("stage_hide", { id });
}

export function stageSend(current, next) {
  last = { current, next };
  return emitEvent("stage-update", last);
}

export async function initStageBridge() {
  await listen("stage-ready", (e) => {
    const id = e.payload && e.payload.id;
    if (id && layouts.has(id)) {
      emitEvent("stage-layout", {
        id,
        layout: resolveLayout(layouts.get(id)),
      });
    }
    emitEvent("stage-timer", timer);
    if (last) emitEvent("stage-update", last);
  });
  window.addEventListener("lw-monitors-changed", () => {
    for (const id of wanted.keys()) sync(id);
  });
}
