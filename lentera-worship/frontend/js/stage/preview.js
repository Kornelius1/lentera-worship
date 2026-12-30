import { $, clamp, debounce, setStatus } from "../core/utils.js";
import { state } from "../core/state.js";
import { on } from "../core/events.js";
import { toPayload } from "./audience.js";
import { nativePreview, getPropSlides } from "./native-bridge.js";
import { convertFileSrc, invoke } from "../core/tauri.js";
import { isBackgroundVisible } from "../../shared/background-state.js";
import { loadOutput } from "../../shared/output-state.js";
import { onPropsChange } from "./props.js";

const SR = window.SlideRenderer;
const pvHost = $("pv-host");
const pv = { dir: 0, raf: 0, loop: null, rate: 1 };
const bgNow = () =>
  state.bgPreview || (isBackgroundVisible() ? state.bg : null);
let stage = null;
let stageW = 1366;
let bgHolder = null;

const readyMedia = (el) =>
  new Promise((res) => {
    if (el.tagName === "IMG") {
      if (el.dataset.live || !el.getAttribute("src")) res();
      else if (el.decode) el.decode().then(res, res);
      else if (el.complete) res();
      else el.onload = el.onerror = res;
    } else if (el.readyState >= 2) res();
    else {
      el.addEventListener("loadeddata", res, { once: true });
      el.addEventListener("error", res, { once: true });
    }
  });

const FIT = { SCALE_BEHAVIOR_FILL: "cover", SCALE_BEHAVIOR_STRETCH: "fill" };

function mediaEl(kind, src, { loop, fit }) {
  const m = document.createElement(kind === "video" ? "video" : "img");
  if (kind === "video") {
    m.muted = true;
    m.loop = !!loop;
    m.playsInline = true;
    m.preload = "auto";
  }
  m.src = src;
  m.style.cssText = `position:absolute;inset:0;width:100%;height:100%;object-fit:${fit};display:block`;
  return m;
}

let bgDispose = null;
const disposeBg = () => {
  bgDispose?.();
  bgDispose = null;
};

function inputBgEl(bg) {
  const fit = bg.scale === "fit" ? "contain" : "cover";
  const isNdi =
    typeof bg.input?.ndi === "string" && bg.input.ndi && window.NdiSource;
  const el = document.createElement(isNdi ? "canvas" : "img");
  el.dataset.live = "1";
  el.style.cssText = `position:absolute;inset:0;width:100%;height:100%;object-fit:${fit};display:block`;
  if (isNdi) {
    bgDispose = window.NdiSource.attach(el, bg.input.ndi, { width: 640 });
  } else if (window.CamSource) {
    window.CamSource.url(bg.input.label)
      .then((u) => {
        el.src = u;
      })
      .catch((e) => console.warn("Failed to preview camera:", e));
  }
  return el;
}

function backgroundEl(bg) {
  disposeBg();
  if (!bg) return null;
  const el = document.createElement("div");
  el.style.cssText = `position:absolute;inset:0;overflow:hidden;opacity:${bg.opacity ?? 1}`;
  if (bg.kind === "color") el.style.background = bg.src;
  else if (bg.kind === "input") {
    if (bg.input?.media === "video" || bg.input?.ndi) el.append(inputBgEl(bg));
  } else
    el.append(
      mediaEl(bg.kind, convertFileSrc(bg.src), {
        loop: bg.loop,
        fit: bg.scale === "fit" ? "contain" : "cover",
      }),
    );
  return el;
}

const VALIGN = { top: "flex-start", middle: "center", bottom: "flex-end" };

function alphaFrameEl(l) {
  const img = document.createElement("img");
  img.style.cssText = `position:absolute;inset:0;width:100%;height:100%;object-fit:${FIT[l.scale] || "contain"};display:block`;
  if (l.path) {
    invoke("video_frame_preview", {
      path: l.path,
      at: l.thumb_at == null ? "auto" : String(l.thumb_at),
    })
      .then((p) => {
        img.src = convertFileSrc(p);
      })
      .catch(() => {});
  }
  return img;
}

function layerEl(l) {
  const el = document.createElement("div");
  const r = l.rect;
  el.style.cssText =
    `position:absolute;left:${r.x}%;top:${r.y}%;width:${r.w}%;height:${r.h}%;` +
    `opacity:${l.opacity ?? 1};transform:rotate(${(SR.ROTATION_SIGN ?? -1) * (l.rotation || 0)}deg);overflow:hidden`;

  if (l.kind === "video" || l.kind === "image") {
    if (!l.src) return null;
    if (l.kind === "video" && l.alpha_mode != null) {
      el.append(alphaFrameEl(l));
      if (Number(l.alpha_mode) === 2) el.style.background = "#000";
    } else {
      el.append(
        mediaEl(l.kind, l.src, {
          loop: l.looped,
          fit: FIT[l.scale] || "contain",
        }),
      );
    }
  } else if (l.kind === "color") {
    el.style.background = l.color || "transparent";
  } else if (l.kind === "text") {
    const st = { ...SR.TEXT_DEFAULTS, ...(l.style || {}) };
    el.style.display = "flex";
    el.style.flexDirection = "column";
    el.style.justifyContent = VALIGN[st.valign] || "center";
    el.dataset.fit = "1";
    const t = document.createElement("div");
    SR.fillText(t, l);
    t.style.cssText =
      `white-space:pre-wrap;word-break:break-word;font-family:${st.fontFamily};font-size:${st.fontSize}px;` +
      `color:${st.color};font-weight:${st.bold ? 700 : 400};font-style:${st.italic ? "italic" : "normal"};` +
      `text-align:${st.align}`;
    el.append(t);
  } else if (l.kind === "input") {
    if (typeof l.input?.ndi === "string" && l.input.ndi && window.NdiSource) {
      const cv = document.createElement("canvas");
      cv.dataset.live = "1";
      cv.style.cssText = `position:absolute;inset:0;width:100%;height:100%;object-fit:${FIT[l.scale] || "contain"};display:block`;
      cv._stopNdi = window.NdiSource.attach(cv, l.input.ndi, { width: 640 });
      el.append(cv);
    } else if (l.input?.media === "video" && !l.input.ndi && window.CamSource) {
      const img = document.createElement("img");
      img.dataset.live = "1";
      img.style.cssText = `position:absolute;inset:0;width:100%;height:100%;object-fit:${FIT[l.scale] || "contain"};display:block`;
      window.CamSource.url(l.input.label)
        .then((u) => {
          if (!img.dataset.dead) img.src = u;
        })
        .catch(() => {});
      el.append(img);
    }
  }
  return el;
}

function applyScale() {
  if (stage && pvHost.clientWidth)
    stage.style.transform = `scale(${pvHost.clientWidth / stageW})`;
}

let bgKey = null;

function syncBackground(bg) {
  const key = bg
    ? [
        bg.kind,
        bg.src,
        bg.input?.ndi || bg.input?.deviceId || bg.input?.label || "",
        bg.loop,
        bg.scale,
      ].join("|")
    : null;
  if (bg && key === bgKey && bgHolder.firstElementChild) {
    bgHolder.firstElementChild.style.opacity = bg.opacity ?? 1;
    return;
  }
  bgKey = key;
  const el = backgroundEl(bg);
  const olds = [...bgHolder.children];
  if (!el) {
    bgHolder.replaceChildren();
    return;
  }
  bgHolder.append(el);
  const media = [...el.querySelectorAll("img, video")];
  const drop = () => olds.forEach((o) => o.remove());
  if (!media.length) drop();
  else
    Promise.race([
      Promise.all(media.map(readyMedia)),
      new Promise((r) => setTimeout(r, 1500)),
    ]).then(drop);
}

let overlayHost = null;
let msg = null;

function messageEl(m, out) {
  const el = document.createElement("div");
  const px = Math.round((out.h * clamp(Number(m.size) || 5, 1, 30)) / 100);
  const pos = String(m.pos || "bottom").toLowerCase();
  const place = pos.includes("top")
    ? "top:0;"
    : pos.includes("mid") || pos.includes("center")
      ? "top:50%;transform:translateY(-50%);"
      : "bottom:0;";
  el.style.cssText =
    `position:absolute;left:0;width:100%;box-sizing:border-box;${place}` +
    `padding:${Math.round(px * 0.3)}px ${Math.round(px * 0.5)}px;` +
    `background:${m.bg || "transparent"};color:${m.color || "#fff"};` +
    `font:700 ${px}px sans-serif;text-align:center;white-space:nowrap;` +
    `overflow:hidden;text-overflow:ellipsis`;
  el.textContent = m.text;
  return el;
}

function syncOverlay() {
  if (!overlayHost) return;
  const out = loadOutput();
  const kids = [];
  if (!propsHidden()) {
    for (const p of getPropSlides()) {
      const box = document.createElement("div");
      box.style.cssText = "position:absolute;inset:0";
      for (const l of p.layers || []) {
        const el = layerEl({
          ...l,
          src: l.path ? convertFileSrc(l.path) : null,
          alpha_mode: l.kind === "video" ? (l.alpha_mode ?? 1) : l.alpha_mode,
        });
        if (el) box.append(el);
      }
      kids.push(box);
    }
  }
  if (msg && msg.visible && msg.text) kids.push(messageEl(msg, out));
  overlayHost.replaceChildren(...kids);
}

function buildStage(slide) {
  const p = slide
    ? toPayload(slide)
    : { content: "", mediaPath: null, width: 1366, height: 768, layers: [] };
  const out = loadOutput();
  stageW = out.w;
  pvHost.style.aspectRatio = `${out.w} / ${out.h}`;

  if (!stage || stage.parentNode !== pvHost) {
    pvHost.replaceChildren();
    stage = document.createElement("div");
    stage.className = "pv-stage";
    bgHolder = document.createElement("div");
    bgHolder.style.cssText = "position:absolute;inset:0";
    bgKey = null;
    overlayHost = document.createElement("div");
    overlayHost.style.cssText =
      "position:absolute;inset:0;z-index:5;pointer-events:none";
    stage.append(bgHolder, overlayHost);
    pvHost.append(stage);
  }
  stage.style.cssText = `width:${out.w}px;height:${out.h}px;overflow:hidden`;

  const old = [...stage.children].filter(
    (c) => c !== bgHolder && c !== overlayHost,
  );

  syncBackground(bgNow());

  const k = Math.min(out.w / p.width, out.h / p.height);
  const tx = (out.w - p.width * k) / 2;
  const ty = (out.h - p.height * k) / 2;
  const fitBox = document.createElement("div");
  fitBox.style.cssText =
    `position:absolute;left:0;top:0;width:${p.width}px;height:${p.height}px;` +
    `transform-origin:0 0;transform:translate(${tx}px,${ty}px) scale(${k});`;
  for (const l of state.blanked ? [] : p.layers) {
    const el = layerEl(l);
    if (el) fitBox.append(el);
  }
  stage.append(fitBox);
  for (const box of fitBox.querySelectorAll("[data-fit]")) {
    const t = box.firstElementChild;
    let size = parseFloat(t.style.fontSize);
    while (t.offsetHeight > box.clientHeight && size > 8) {
      size -= 1;
      t.style.fontSize = `${size}px`;
    }
  }
  const fresh = [fitBox];
  syncOverlay();
  applyScale();

  const media = fresh.flatMap((e) => [...e.querySelectorAll("img, video")]);
  const dropOld = () =>
    old.forEach((c) => {
      c.querySelectorAll("img[data-live], canvas[data-live]").forEach((im) => {
        im.dataset.dead = "1";
        im._stopNdi?.();
      });
      c.remove();
    });
  if (!media.length) dropOld();
  else
    Promise.race([
      Promise.all(media.map(readyMedia)),
      new Promise((r) => setTimeout(r, 400)),
    ]).then(dropOld);
}

const RATES = [0.5, 1, 1.5, 2];
const pvVideos = () => [...pvHost.querySelectorAll("video:not([data-live])")];
const pvMain = () =>
  pvVideos()
    .filter((v) => Number.isFinite(v.duration))
    .sort((a, b) => b.duration - a.duration)[0];

function pvUi() {
  const toggle = $("pv-toggle");
  if (toggle) {
    toggle.setAttribute("aria-pressed", String(pv.dir !== 0));
    toggle.classList.toggle("playing", pv.dir !== 0);
  }
  const loop = $("pv-loop");
  if (loop) {
    const on = pv.loop !== null ? pv.loop : !!(pvMain() || pvVideos()[0])?.loop;
    loop.setAttribute("aria-pressed", String(on));
    loop.classList.toggle("active", on);
  }
  const speed = $("pv-speed");
  if (speed) {
    speed.textContent = `${pv.rate}×`;
    speed.title = `Kecepatan ${pv.rate}×`;
  }
  pvScrubUi();
}

function pvScrubUi() {
  const seek = $("pv-seek");
  const main = pvMain();
  if (!seek) return;
  seek.disabled = !main;
  if (!main || !main.duration) {
    seek.value = 0;
    return;
  }
  seek.value = String(Math.round((main.currentTime / main.duration) * 1000));
}

function pvStop() {
  cancelAnimationFrame(pv.raf);
  pv.raf = 0;
  pv.dir = 0;
  pvVideos().forEach((v) => v.pause());
  pvUi();
}

function pvTick() {
  if (pvVideos().every((v) => v.ended || v.paused)) return pvStop();
  pvScrubUi();
  pv.raf = requestAnimationFrame(pvTick);
}

function pvPlay() {
  cancelAnimationFrame(pv.raf);
  pv.dir = 1;
  for (const v of pvVideos()) {
    if (v.ended) v.currentTime = 0;
    v.playbackRate = pv.rate;
    v.play().catch(() => {});
  }
  pv.raf = requestAnimationFrame(pvTick);
  pvUi();
}

function seekBy(delta) {
  for (const v of pvVideos()) {
    if (Number.isFinite(v.duration))
      v.currentTime = clamp(v.currentTime + delta, 0, v.duration);
  }
  pvScrubUi();
}

function applyVideoPrefs() {
  for (const v of pvVideos()) {
    if (pv.loop !== null) v.loop = pv.loop;
    v.playbackRate = pv.rate;
  }
}

let nativeImg = null;
let nativeOn = false;

const MODE_KEY = "lw-preview-mode";
const MODES = ["auto", "native", "static", "proxy"];

function suggestMode() {
  const cores = navigator.hardwareConcurrency || 2;
  const mem = navigator.deviceMemory || 4;
  return cores >= 8 && mem >= 8 ? "native" : "static";
}

function savedMode() {
  try {
    const v = localStorage.getItem(MODE_KEY);
    return MODES.includes(v) ? v : "auto";
  } catch {
    return "auto";
  }
}

let pvChoice = savedMode();
const effectiveMode = () => {
  const m = pvChoice === "auto" ? suggestMode() : pvChoice;
  return m === "proxy" ? "static" : m;
};

let pvCfg = null;
let frameListener = null;
let frameShown = 0;
let frameBusy = false;
let lastUrl = null;
let lowFpsCount = 0;

function propsHidden() {
  const pane = document.getElementById("props");
  return !!pane && (pane.classList.contains("lw-off") || pane.hidden);
}

async function showFrame(path, n) {
  if (!nativeImg || n <= frameShown || frameBusy) return;
  frameBusy = true;
  try {
    const buf = await invoke("preview_frame", { path });
    const url = URL.createObjectURL(new Blob([buf], { type: "image/jpeg" }));
    const next = new Image();
    next.onload = () => {
      frameShown = n;
      nativeImg.src = url;
      nativeImg.style.visibility = "visible";
      if (lastUrl) URL.revokeObjectURL(lastUrl);
      lastUrl = url;
      frameBusy = false;
    };
    next.onerror = () => {
      URL.revokeObjectURL(url);
      frameBusy = false;
    };
    next.src = url;
  } catch {
    frameBusy = false;
  }
}

async function startNativePreview() {
  const out = loadOutput();
  pvHost.style.aspectRatio = `${out.w} / ${out.h}`;
  nativeImg = document.createElement("img");
  nativeImg.style.cssText =
    "position:absolute;inset:0;width:100%;height:100%;object-fit:contain;visibility:hidden;z-index:5;pointer-events:none";
  pvHost.replaceChildren(nativeImg);
  stage = null;
  nativeOn = true;
  frameShown = 0;
  pvCfg = await nativePreview(!propsHidden());
  if (!frameListener) {
    frameListener = await window.__TAURI__.event.listen(
      "player-status",
      (e) => {
        const line = String(e.payload ?? "");
        if (line.startsWith("frame: ") && pvCfg && nativeOn)
          showFrame(pvCfg.path, Number(line.slice(7)));
        const m = /^info: fps audience ([\d.]+)/.exec(line);
        if (m && nativeOn && Number(m[1]) > 5) {
          lowFpsCount = Number(m[1]) < 40 ? lowFpsCount + 1 : 0;
          if (lowFpsCount === 3) {
            setStatus(
              "Preview native membebani mesin. Pilih mode Statis di panel Preview.",
            );
          }
        }
      },
    );
  }
}

function stopNativePreview() {
  nativeOn = false;
  nativeImg = null;
  lowFpsCount = 0;
  nativePreview(false);
  pvHost.replaceChildren();
  stage = null;
  renderPreview();
}

function applyMode() {
  const want = effectiveMode();
  if (want === "native" && !nativeOn) {
    startNativePreview().catch((err) => {
      console.error("preview native:", err);
      stopNativePreview();
    });
  } else if (want !== "native" && nativeOn) {
    stopNativePreview();
  } else if (want !== "native") {
    nativePreview(false);
    renderPreview();
  }
  const sel = document.getElementById("pv-mode");
  if (sel) {
    sel.value = pvChoice;
    sel.title =
      pvChoice === "auto"
        ? `Otomatis: memakai ${want === "native" ? "Native" : "Statis"} untuk mesin ini`
        : "";
  }
}

export function setPreviewMode(m) {
  pvChoice = MODES.includes(m) ? m : "auto";
  try {
    localStorage.setItem(MODE_KEY, pvChoice);
  } catch {}
  applyMode();
}

export function renderPreview({ keep = false } = {}) {
  if (nativeOn) {
    pvUi();
    return;
  }
  const prev = keep
    ? { times: pvVideos().map((v) => v.currentTime), dir: pv.dir }
    : null;
  cancelAnimationFrame(pv.raf);
  pv.raf = 0;
  pv.dir = 0;

  const slide = state.slides[state.activeIndex];

  const empty = !slide && !bgNow();
  pvHost.hidden = false;
  pvHost.classList.toggle("empty", empty);

  buildStage(slide);
  applyVideoPrefs();

  const vids = pvVideos();
  if (prev) {
    vids.forEach((v, i) => {
      const t = prev.times[i];
      if (t)
        v.addEventListener(
          "loadedmetadata",
          () => {
            v.currentTime = t;
          },
          { once: true },
        );
    });
  }
  if (vids.length && (!prev || prev.dir !== 0)) pvPlay();
  else pvUi();
}

export const renderPreviewSoon = debounce(
  () => renderPreview({ keep: true }),
  150,
);

export function refreshPreviewBackground() {
  if (nativeOn) return;
  const slide = state.slides[state.activeIndex];
  if (!stage) return renderPreview();
  pvHost.classList.toggle("empty", !slide && !bgNow());
  syncBackground(bgNow());
  applyVideoPrefs();
  if (pvVideos().length) pvPlay();
  else pvUi();
}

export function initPreview() {
  pvHost.addEventListener("loadedmetadata", pvScrubUi, true);
  new ResizeObserver(applyScale).observe(pvHost);

  const toggle = () => (pv.dir !== 0 ? pvStop() : pvPlay());
  $("pv-toggle").addEventListener("click", toggle);
  pvHost.addEventListener("click", () => {
    if (pvVideos().length) toggle();
  });
  $("pv-restart").addEventListener("click", () => {
    for (const v of pvVideos()) v.currentTime = 0;
    pvPlay();
  });
  $("pv-back").addEventListener("click", () => seekBy(-5));
  $("pv-fwd").addEventListener("click", () => seekBy(5));
  $("pv-loop").addEventListener("click", () => {
    pv.loop = !(pvMain() || pvVideos()[0])?.loop;
    applyVideoPrefs();
    pvUi();
  });
  $("pv-speed").addEventListener("click", () => {
    pv.rate = RATES[(RATES.indexOf(pv.rate) + 1) % RATES.length];
    applyVideoPrefs();
    pvUi();
  });

  const seek = $("pv-seek");
  let resume = false;
  seek.addEventListener("pointerdown", () => {
    resume = pv.dir !== 0;
  });
  seek.addEventListener("input", () => {
    if (pv.dir !== 0) pvStop();
    const f = Number(seek.value) / 1000;
    for (const v of pvVideos())
      if (Number.isFinite(v.duration)) v.currentTime = f * v.duration;
  });
  seek.addEventListener("change", () => {
    if (resume) pvPlay();
    resume = false;
  });

  on("slides:loaded", () => renderPreview());
  on("slide:shown", () => renderPreview());
  on("blank:changed", () => renderPreview({ keep: true }));

  window.__TAURI__.event.listen("output-changed", () => {
    renderPreview({ keep: true });
    if (nativeOn) nativePreview(!propsHidden());
  });

  const pane = document.getElementById("props");
  if (pane) {
    let last = null;
    new MutationObserver(() => {
      const hidden = propsHidden();
      if (hidden === last) return;
      last = hidden;
      if (nativeOn) nativePreview(!hidden);
      else syncOverlay();
    }).observe(pane, {
      attributes: true,
      attributeFilter: ["class", "hidden"],
    });
  }

  const sel = document.getElementById("pv-mode");
  if (sel) sel.addEventListener("change", () => setPreviewMode(sel.value));

  onPropsChange(syncOverlay);
  window.__TAURI__.event.listen("message-event", (e) => {
    msg = e.payload || null;
    syncOverlay();
  });
  applyMode();
}
