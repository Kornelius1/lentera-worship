const KEY = "lw-output";
const DEFAULT = { w: 1920, h: 1080, fps: 30 };
const FPS_OPTIONS = [24, 30, 60];

function normFps(v) {
  const n = Math.round(Number(v));
  return FPS_OPTIONS.includes(n) ? n : DEFAULT.fps;
}

export function loadOutput() {
  try {
    const o = JSON.parse(localStorage.getItem(KEY));
    if (o && o.w > 0 && o.h > 0) {
      return { ...DEFAULT, ...o, fps: normFps(o.fps ?? DEFAULT.fps) };
    }
  } catch {}
  return { ...DEFAULT };
}

export async function saveOutput(patch) {
  const next = { ...loadOutput(), ...patch };
  next.fps = normFps(next.fps);
  try {
    localStorage.setItem(KEY, JSON.stringify(next));
  } catch {}
  await window.__TAURI__.event.emit("output-changed", next);
  return next;
}