// Mengirim payload slide ke jendela audience.
import { $, setStatus } from "../core/utils.js";
import { state } from "../core/state.js";
import { convertFileSrc } from "../core/tauri.js";
import { loadOutput } from "../../shared/output-state.js";
import { stageSend } from "./stage-bridge.js";
import {
  nativeSetSlide,
  nativeShow,
  nativeMonitors,
  getNativeScreen,
} from "./native-bridge.js";

export function emitPayload(payload) {
  state.buildStep = 0;
  console.log(
    "stage payload",
    payload.layers.map((l) => l.kind),
  );
  nativeSetSlide(payload);
  const n = state.slides[state.liveIndex + 1];
  stageSend(payload, n ? toPayload(n) : null);
}

const isUrl = (v) =>
  typeof v === "string" &&
  /^(https?:|asset:|http:\/\/asset\.localhost|blob:|data:)/i.test(v);

export function toPayload(slide) {
  const out = loadOutput();
  const layers = [...(slide.layers || [])]
    .sort((a, b) => (a.z ?? 0) - (b.z ?? 0))
    .map((l) => {
      const candidate = l.path && l.status === "OK" ? l.path : (l.src ?? null);
      const src =
        !candidate || isUrl(candidate) ? candidate : convertFileSrc(candidate);
      const isMov =
        l.kind === "video" &&
        typeof l.path === "string" &&
        /\.mov$/i.test(l.path);
      let alpha_mode = l.alpha_mode == null && isMov ? 0 : l.alpha_mode;
      if (alpha_mode > 2) alpha_mode = 0;
      else if (alpha_mode == null && isMov) alpha_mode = 0;
      return { ...l, src, alpha_mode };
    });
  const firstMedia = layers.find((l) => l.src);
  return {
    content: slide.content,
    stageText: slide.stageText || "",
    mediaPath: firstMedia ? firstMedia.src : null,
    width: slide.slide_width || out.w,
    height: slide.slide_height || out.h,
    layers,
  };
}

export function setBlanked(v) {
  state.blanked = v;
  const b = $("tb-blank");
  if (b) b.setAttribute("aria-pressed", String(!!v));
}

export function emitBlank() {
  setBlanked(true);
  emitPayload({
    content: "",
    mediaPath: null,
    width: 1366,
    height: 768,
    layers: [],
  });
}

let emitTimer;
export const cancelScheduledEmit = () => clearTimeout(emitTimer);
export function scheduleEmit(i) {
  clearTimeout(emitTimer);
  emitTimer = setTimeout(() => {
    if (i === state.activeIndex && !state.blanked)
      emitPayload(toPayload(state.slides[i]));
  }, 250);
}

document.addEventListener("click", async (e) => {
  const b = e.target.closest?.("#tb-audience");
  if (!b) return;
  const on = b.getAttribute("aria-pressed") !== "true";
  b.setAttribute("aria-pressed", String(on));
  nativeShow(on);
  if (!on) return;
  const i = state.liveIndex;
  if (i >= 0 && !state.blanked && state.slides[i])
    emitPayload(toPayload(state.slides[i]));
  const mons = await nativeMonitors();
  const sc = getNativeScreen();
  const has = (s) =>
    s.monitor
      ? mons.some(
          (m) =>
            m.name === s.monitor.name &&
            m.w === s.monitor.w &&
            m.h === s.monitor.h,
        )
      : !!mons[s.index];
  const full =
    sc.mode === "monitor" ? has(sc) : sc.mode === "auto" && mons.length > 1;
  setStatus(
    full ? "Audience: second screen (fullscreen)." : "Audience: test window.",
  );
});
