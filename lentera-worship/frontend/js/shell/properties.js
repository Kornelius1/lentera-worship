// Panel Properties: Ratakan, Rotasi, Opasitas untuk layer terpilih.
import { $, clamp, round } from "../core/utils.js";
import { emit } from "../core/bus.js";
import { state, curLayer } from "../core/state.js";
import { on } from "../core/events.js";
import { scheduleEmit } from "../stage/audience.js";
import { renderThumb, refreshThumbBackgrounds } from "../sorter/fg-slides.js";
import { renderPreviewSoon } from "../stage/preview.js";

function alignLayer(l, how) {
  const r = (l.rect ||= { x: 0, y: 0, w: 100, h: 100 });
  const f = {
    left: () => (r.x = 0),
    center: () => (r.x = (100 - r.w) / 2),
    right: () => (r.x = 100 - r.w),
    top: () => (r.y = 0),
    middle: () => (r.y = (100 - r.h) / 2),
    bottom: () => (r.y = 100 - r.h),
  }[how];
  if (f) f();
}

function fillProps() {
  const slide = state.slides[state.activeIndex];
  const has = !!slide && (slide.layers || []).length > 0;
  $("props-empty").hidden = has;
  $("props-body").hidden = !has;
  $("props-empty").textContent = slide
    ? "This slide has no layers."
    : "Select a slide first.";
  const ta = $("p-stage-text");
  if (ta) ta.value = slide?.stageText || "";
  if (has) fillFields();
}

// pengganti rebuildLayerSelect: hanya menentukan layer terpilih
function pickLayer(want) {
  const layers = state.slides[state.activeIndex]?.layers || [];
  const firstText = layers.findIndex((l) => l.kind === "text");
  state.selectedLayer = layers.length
    ? want != null
      ? want
      : firstText >= 0
        ? firstText
        : 0
    : -1;
  fillProps();
}

function fillFields() {
  const l = curLayer();
  if (!l) return;
  $("p-opacity").value = l.opacity;
  $("p-opacity-v").textContent = Math.round(l.opacity * 100) + "%";
  $("p-rotation").value = round(l.rotation || 0);
  const row = $("p-thumb-row");
  if (row) {
    row.hidden = l.kind !== "video";
    const v = l.thumb_at;
    const mode =
      v === "first" ? "first" : v == null || v === "auto" ? "auto" : "sec";
    $("p-thumb-mode").value = mode;
    $("p-thumb-sec").value = mode === "sec" ? String(v) : "";
    $("p-thumb-sec").hidden = mode !== "sec";
  }
}

function touched() {
  renderThumb(state.activeIndex);
  refreshThumbBackgrounds();
  renderPreviewSoon();
  scheduleEmit(state.activeIndex);
}

function bind(id, fn) {
  const el = $(id);
  if (!el) return;
  el.addEventListener("input", (e) => {
    const l = curLayer();
    if (!l) return;
    const v = e.target.valueAsNumber;
    if (!Number.isFinite(v)) return;
    fn(l, v);
    touched();
  });
}

export function initProperties() {
  const wrap = document.createElement("div");
  wrap.className = "prop-row";
  const lab = document.createElement("label");
  lab.textContent = "Teks stage";
  lab.htmlFor = "p-stage-text";
  const ta = document.createElement("textarea");
  ta.id = "p-stage-text";
  ta.rows = 4;
  ta.placeholder = "Teks untuk layar stage, tidak tampil ke jemaat";
  ta.style.width = "100%";
  wrap.append(lab, ta);
  $("props-body").append(wrap);
  let saveTimer;
  ta.addEventListener("input", (e) => {
    const s = state.slides[state.activeIndex];
    if (!s) return;
    s.stageText = e.target.value;
    scheduleEmit(state.activeIndex);
    const index = state.activeIndex;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      emit("slide:stage-text", {
        index,
        itemId: s.itemId,
        groupId: s.groupId,
        text: s.stageText,
      });
    }, 500);
  });

  const tw = document.createElement("div");
  tw.className = "prop-row";
  tw.id = "p-thumb-row";
  const tl = document.createElement("label");
  tl.textContent = "Thumbnail";
  tl.htmlFor = "p-thumb-mode";
  const tm = document.createElement("select");
  tm.id = "p-thumb-mode";
  tm.innerHTML =
    '<option value="first">Frame awal</option>' +
    '<option value="auto">Otomatis</option>' +
    '<option value="sec">Manual (detik)</option>';
  const tn = document.createElement("input");
  tn.type = "number";
  tn.id = "p-thumb-sec";
  tn.min = "0";
  tn.max = "60";
  tn.step = "0.5";
  tn.style.width = "70px";
  tw.append(tl, tm, tn);
  $("props-body").append(tw);

  const applyThumb = () => {
    const l = curLayer();
    if (!l || l.kind !== "video") return;
    if (tm.value === "first") l.thumb_at = "first";
    else if (tm.value === "auto") l.thumb_at = "auto";
    else l.thumb_at = Math.max(0, Number(tn.value) || 0);
    tn.hidden = tm.value !== "sec";
    touched();
  };
  tm.addEventListener("change", applyThumb);
  tn.addEventListener("input", applyThumb);
  bind("p-opacity", (l, v) => {
    l.opacity = clamp(v, 0, 1);
    $("p-opacity-v").textContent = Math.round(l.opacity * 100) + "%";
  });
  bind("p-rotation", (l, v) => {
    l.rotation = v;
  });

  $("props").addEventListener("click", (e) => {
    const b = e.target.closest("[data-ralign]");
    const l = curLayer();
    if (!b || !l) return;
    alignLayer(l, b.dataset.ralign);
    touched();
  });

  on("slides:loaded", fillProps);
  on("slide:shown", (changed) => {
    if (changed) pickLayer();
  });
  on("layer:added", (index) => {
    pickLayer(index);
    touched();
  });
}
